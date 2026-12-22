<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import DialogButton from "../lib/dialog/DialogButton.svelte";
  import DialogButtons from "../lib/dialog/DialogButtons.svelte";
  import DialogSurface from "../lib/dialog/DialogSurface.svelte";
  import FullscreenActionButton from "../lib/FullscreenActionButton.svelte";
  import Icon from "../lib/Icon.svelte";
  import { t } from "../lib/i18n.svelte";
  import PartyAvatar from "../lib/party/PartyAvatar.svelte";
  import PartyChat from "../lib/party/PartyChat.svelte";
  import PartyJoin from "../lib/party/PartyJoin.svelte";
  import PartyMediaHeader from "../lib/party/PartyMediaHeader.svelte";
  import PartyOverview from "../lib/party/PartyOverview.svelte";
  import PartyTabs from "../lib/party/PartyTabs.svelte";
  import SettingsSwitchRow from "../lib/settings/SettingsSwitchRow.svelte";
  import {
    companionLeave,
    companionStart,
    endParty,
    isPartyCode,
    leaveParty,
    normalizePartyCode,
    partyMediaDisplayTitle,
    partyStore,
    setPartyHostOnly,
    setPartySharing,
    startParty,
    type PartyMedia,
    type PartyPartyView,
  } from "../lib/party.svelte";

  let {
    initialCode = "",
    onBack,
    onWatch,
  }: {
    initialCode?: string;
    onBack: () => void;
    onWatch: (media: PartyMedia) => void;
  } = $props();

  let linkable = $state(false);
  const view = $derived(partyStore.state);
  const party = $derived(view?.party ?? null);
  const companion = $derived(view?.companion ?? { link: null, error: null });
  const linked = $derived(linkable && (companion.link !== null || companion.error !== null));
  const initialTarget = untrack(() => normalizePartyCode(initialCode ?? ""));
  const initialParty = untrack(() => partyStore.state?.party ?? null);
  let joined = $state<PartyPartyView | null>(null);
  let joining = $state(
    initialParty === null ||
      (isPartyCode(initialTarget) && initialTarget !== initialParty.code),
  );
  let pendingCode = $state(
    isPartyCode(initialTarget) && initialTarget !== initialParty?.code ? initialTarget : "",
  );
  let showChat = $state(false);
  let endConfirm = $state(false);
  let mounted = true;

  const mode = $derived(
    joined !== null ? "joined" : party !== null && !joining ? "party" : "join",
  );

  function onJoined(next: PartyPartyView) {
    pendingCode = "";
    joining = false;
    joined = next;
  }

  $effect(() => {
    const current = joined;
    if (!current) return;
    const timer = setTimeout(() => {
      if (!mounted) return;
      onWatch(current.media);
      joined = null;
    }, 1600);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const unread = view?.chat.unread ?? 0;
    if (unread > 0) showChat = true;
  });

  $effect(() => {
    if (!joined && party && !pendingCode) joining = false;
  });

  onMount(() => {
    void startParty();
    const currentParty = partyStore.state?.party ?? null;
    const linkableNow = !initialCode && currentParty === null;
    linkable = linkableNow;
    if (linkableNow) void companionStart().catch(() => undefined);
  });

  onDestroy(() => {
    mounted = false;
    if (linkable) void companionLeave().catch(() => undefined);
  });

  async function leave() {
    await leaveParty().catch(() => undefined);
  }

  async function confirmEnd() {
    endConfirm = false;
    await endParty().catch(() => undefined);
  }

</script>

<div class="party-page" data-compose-route>
  <!-- `NuvioScreen` + `NuvioScreenHeader`: 16 dp sides, 10 dp top; a 48 dp back `IconButton`,
       8 dp, the `displayLarge` title, and the 48 dp fullscreen action at the end. -->
  <header class="party-header">
    <div class="leading">
      <button type="button" class="back" aria-label={t("action_back")} onclick={onBack}>
        <Icon name="arrowBack" size={24} />
      </button>
      <h1>{t("party_title")}</h1>
    </div>
    <FullscreenActionButton size={48} iconSize={24} />
  </header>

  <div class="party-body" class:centered={linked}>
    {#if linked}
      {#if companion.link}
        {@const link = companion.link}
        {@const seat = link.members.find((member) => member.id === link.memberId) ?? null}
        <div class="companion">
          <div class="companion-head">
            {#if seat}
              <PartyAvatar
                name={seat.displayName}
                image={seat.avatarUrl}
                color={seat.avatarColor}
                size={40}
              />
            {/if}
            <div class="companion-copy">
              <div class="companion-name">
                {t("party_companion_chatting_as", seat?.displayName ?? "")}
              </div>
              <div class="companion-media" class:reconnecting={link.reconnecting}>
                {link.reconnecting
                  ? t("party_reconnecting")
                  : partyMediaDisplayTitle(link.media)}
              </div>
            </div>
          </div>
          <PartyChat />
        </div>
      {:else if companion.error}
        <div class="companion-error">
          <Icon name="linkOff" size={36} />
          <p>
            {companion.error === "seat_left"
              ? t("party_companion_seat_left")
              : t("party_error_ended")}
          </p>
          <DialogButton text={t("action_back")} onclick={onBack} />
        </div>
      {/if}
    {:else if mode === "party" && party}
      <PartyTabs chatSelected={showChat} unread={view?.chat.unread ?? 0} onSelect={(value) => (showChat = value)} />
      {#if showChat}
        <PartyChat />
      {:else}
        <div class="party-content">
          <PartyMediaHeader media={party.media} />
          <PartyOverview {party} />
          {#if party.isHost}
            <div class="host-settings">
              <SettingsSwitchRow
                title={t("party_host_only_title")}
                description={t("party_host_only_description")}
                checked={party.hostOnly}
                padded={false}
                onchange={(value) => void setPartyHostOnly(value).catch(() => undefined)}
              />
              <SettingsSwitchRow
                title={t("party_share_title")}
                description={t("party_share_description")}
                checked={party.sharing}
                padded={false}
                onchange={(value) => void setPartySharing(value).catch(() => undefined)}
              />
            </div>
          {:else if party.hostOnly}
            <div class="host-only-note">
              <Icon name="lock" size={18} />
              <span>{t("party_host_only_note")}</span>
            </div>
          {/if}
          <div class="actions">
            <DialogButton
              text={t("party_watch_with_party")}
              style="primary"
              onclick={() => onWatch(party.media)}
            />
            <DialogButton text={t("party_leave")} onclick={() => void leave()} />
            {#if party.isHost && party.members.length > 1}
              <DialogButton
                text={t("party_end")}
                style="destructive"
                onclick={() => (endConfirm = true)}
              />
            {/if}
          </div>
        </div>
      {/if}
    {:else if mode === "joined"}
      {@const current = joined ?? party}
      {#if current}
        <div class="joined">
          <div class="joined-stack">
            {#each current.members.slice(0, 3) as member (member.id)}
              <PartyAvatar
                name={member.displayName}
                image={member.avatarUrl}
                color={member.avatarColor}
                size={48}
              />
            {/each}
          </div>
          <h2>{t("party_joined_title")}</h2>
          {#if current.hostMemberId}
            {@const host = current.members.find((member) => member.id === current.hostMemberId)}
            {#if host}
              <div class="joined-host">
                <PartyAvatar
                  name={host.displayName}
                  image={host.avatarUrl}
                  color={host.avatarColor}
                  size={24}
                />
                <span>{t("party_hosted_by", host.displayName)}</span>
              </div>
            {/if}
          {/if}
          <div class="joined-media">
            <PartyMediaHeader media={current.media} centered />
          </div>
        </div>
      {/if}
    {:else}
      <PartyJoin
        initialCode={pendingCode}
        onJoined={(next) => {
          onJoined(next);
        }}
      />
    {/if}
  </div>
</div>

{#if endConfirm && party}
  <DialogSurface
    title={t("party_end_title")}
    message={t("party_end_message")}
    onDismissRequest={() => (endConfirm = false)}
  >
    <DialogButtons>
      <DialogButton text={t("action_cancel")} onclick={() => (endConfirm = false)} />
      <DialogButton text={t("party_end")} style="destructive" onclick={() => void confirmEnd()} />
    </DialogButtons>
  </DialogSurface>
{/if}

<style>
  .party-page {
    display: flex;
    flex-direction: column;
    min-height: 100vh;
    box-sizing: border-box;
    padding: 10px 16px 0;
    background: var(--nuvio-bg);
    color: var(--nuvio-text);
  }

  .party-header {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    padding-bottom: 4px;
  }

  .leading {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  /* `displayLarge`: 38 / 42, Bold, -1.2 sp. */
  .party-header h1 {
    margin: 0;
    font-size: calc(38px * var(--nuvio-font-scale));
    font-weight: 700;
    line-height: calc(42px * var(--nuvio-font-scale));
    letter-spacing: calc(-1.2px * var(--nuvio-font-scale));
  }

  .back {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--nuvio-text);
    cursor: pointer;
  }

  :root:not([data-nav-active="true"]) .back:hover {
    background: var(--nuvio-overlay-hover);
  }

  .back:focus-visible {
    outline: 2px solid var(--nuvio-focus-ring);
  }

  .party-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    width: 100%;
    max-width: 520px;
    min-height: 0;
    margin: 0 auto;
    padding: 16px 0 0;
    box-sizing: border-box;
  }

  .party-body.centered {
    justify-content: flex-start;
  }

  .party-content {
    display: flex;
    flex-direction: column;
    gap: 24px;
    width: 100%;
    padding: 8px 0 32px;
  }

  .host-settings {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .host-only-note {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--nuvio-text-muted);
    font-size: calc(13px * var(--nuvio-font-scale));
    line-height: calc(18px * var(--nuvio-font-scale));
  }

  .actions {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 100%;
  }

  .companion {
    display: flex;
    flex: 1;
    flex-direction: column;
    width: 100%;
    min-height: 0;
  }

  .companion-head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 0 16px;
  }

  .companion-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .companion-name {
    overflow: hidden;
    color: var(--nuvio-text);
    font-size: calc(14px * var(--nuvio-font-scale));
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .companion-media {
    overflow: hidden;
    color: var(--nuvio-text-muted);
    font-size: calc(12px * var(--nuvio-font-scale));
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .companion-media.reconnecting {
    color: var(--nuvio-accent);
  }

  .companion-error {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 16px;
    width: 100%;
    padding-bottom: 64px;
    color: var(--nuvio-text-muted);
    text-align: center;
  }

  .companion-error p {
    max-width: 360px;
    margin: 0;
    color: var(--nuvio-text);
    font-size: calc(16px * var(--nuvio-font-scale));
    line-height: calc(22px * var(--nuvio-font-scale));
  }

  .joined {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    width: 100%;
    padding-top: 24px;
    text-align: center;
  }

  .joined-stack {
    display: flex;
    justify-content: center;
  }

  .joined-stack :global(.avatar + .avatar) {
    margin-left: -14px;
  }

  .joined h2 {
    margin: 0;
    font-size: calc(24px * var(--nuvio-font-scale));
    font-weight: 600;
  }

  .joined-host {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
  }

  .joined-media {
    width: 100%;
    margin-top: 16px;
  }
</style>
