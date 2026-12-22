<script lang="ts">
  import { t } from "../i18n.svelte";

  import { onDestroy, onMount } from "svelte";
  import NuvioModalBottomSheet from "../NuvioModalBottomSheet.svelte";
  import SettingsOutlinedTextField from "../settings/SettingsOutlinedTextField.svelte";
  import {
    openExternalUrl,
    serversPlexAccount,
    serversPlexCheckPin,
    serversPlexClearPending,
    serversPlexClose,
    serversPlexFinish,
    serversPlexPending,
    serversPlexReach,
    serversPlexStartPin,
    type PlexHomeUser,
    type PlexPin,
    type PlexServerView,
    type ServerConnectionView,
    type ServerFailure,
  } from "../api";
  import SheetHeader from "./SheetHeader.svelte";
  import SignInCodeCard from "./SignInCodeCard.svelte";
  import SignInErrorText from "./SignInErrorText.svelte";
  import SignInPicker from "./SignInPicker.svelte";
  import SignInPrimaryButton from "./SignInPrimaryButton.svelte";
  import SignInStatusLine from "./SignInStatusLine.svelte";
  import SignInTextButton from "./SignInTextButton.svelte";
  import { asFailure, failureMessage, isCancelledFailure } from "./serverUi.svelte";

  // `PlexSignInSheet.kt` with `PlexSignInFlow.kt`. Tokens never reach the UI: the shell keeps the
  // linked account, the Home users and every server token for the current sign-in.
  let {
    onConnected,
    onDismiss,
  }: {
    onConnected: (connection: ServerConnectionView) => void;
    onDismiss: () => void;
  } = $props();

  type Step = "CODE" | "SERVERS" | "USERS" | "PIN" | "SIGNING_IN" | "FAILED";
  type Mode = "BROWSER" | "LINK";
  type Phase = "STARTING" | "WAITING" | "EXPIRED";

  const POLL_MS = 2_000;
  const POLL_BACKOFF_MAX_MS = 15_000;
  const CODE_RENEW_FOR_MS = 10 * 60_000;
  const MAX_PIN_LENGTH = 8;
  const LINK_PAGE = "plex.tv/link";

  let step = $state<Step>("CODE");
  let mode = $state<Mode>("BROWSER");
  let codePhase = $state<Phase>("STARTING");
  let pin = $state<PlexPin | null>(null);
  let authPage = $state<string | null>(null);
  let accountName = $state<string | null>(null);
  let servers = $state<PlexServerView[]>([]);
  let serversLoading = $state(false);
  let server = $state<PlexServerView | null>(null);
  let users = $state<PlexHomeUser[]>([]);
  let pinFor = $state<PlexHomeUser | null>(null);
  let pinWrong = $state(false);
  let busy = $state(false);
  let error = $state<ServerFailure | null>(null);
  let opened = $state(false);
  let enteredPin = $state("");

  /** Bumped to cancel the running job (`job?.cancel()`). */
  let generation = 0;

  const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  function reset(nextMode: Mode) {
    step = "CODE";
    mode = nextMode;
    codePhase = "STARTING";
    pin = null;
    authPage = null;
    accountName = null;
    servers = [];
    serversLoading = false;
    server = null;
    users = [];
    pinFor = null;
    pinWrong = false;
    busy = false;
    error = null;
    opened = false;
  }

  /** `start`: picks up a browser sign-in still waiting from before, or starts a new one. */
  async function start() {
    const saved = await serversPlexPending().catch(() => null);
    if (!saved || saved.pin.expiresAtMs <= Date.now()) {
      newCode("BROWSER");
      return;
    }
    const job = ++generation;
    reset("BROWSER");
    codePhase = "WAITING";
    pin = saved.pin;
    authPage = saved.authPage;
    void runCode(job, "BROWSER", saved.pin);
  }

  function newCode(nextMode: Mode = mode) {
    const job = ++generation;
    void serversPlexClearPending();
    reset(nextMode);
    void runCode(job, nextMode, null);
  }

  /** Plex codes last a few minutes, so new ones keep coming for a while when nobody approves one. */
  async function runCode(job: number, codeMode: Mode, first: PlexPin | null) {
    const startedAt = Date.now();
    let next = first;
    while (Date.now() - startedAt < CODE_RENEW_FOR_MS) {
      let current = next;
      if (!current) {
        try {
          const view = await serversPlexStartPin(codeMode === "BROWSER");
          if (job !== generation) return;
          current = view.pin;
          authPage = view.authPage;
        } catch (failure) {
          if (job === generation) fail(failure);
          return;
        }
      }
      next = null;
      pin = current;
      codePhase = "WAITING";
      error = null;
      const isLinked = await awaitLink(job, current);
      if (job !== generation) return;
      if (isLinked) {
        await linked(job);
        return;
      }
    }
    void serversPlexClearPending();
    codePhase = "EXPIRED";
  }

  /** A failed check is retried, more slowly, until the code runs out. */
  async function awaitLink(job: number, current: PlexPin): Promise<boolean> {
    let waitMs = POLL_MS;
    while (Date.now() < current.expiresAtMs) {
      await sleep(waitMs);
      if (job !== generation) return false;
      let status: "waiting" | "expired" | "linked";
      try {
        status = await serversPlexCheckPin(current);
        waitMs = POLL_MS;
      } catch {
        waitMs = Math.min(waitMs * 2, POLL_BACKOFF_MAX_MS);
        continue;
      }
      if (status === "linked") return true;
      if (status === "expired") return false;
    }
    return false;
  }

  async function linked(job: number) {
    step = "SERVERS";
    serversLoading = true;
    try {
      const account = await serversPlexAccount();
      if (job !== generation) return;
      accountName = account.accountName;
      servers = account.servers;
      const reached = await serversPlexReach();
      if (job !== generation) return;
      users = reached.users;
      servers = reached.servers;
    } catch (failure) {
      if (job === generation) fail(failure);
      return;
    }
    serversLoading = false;
    if (servers.length === 1 && servers[0].reach !== "OFFLINE") pickServer(servers[0]);
  }

  function pickServer(picked: PlexServerView) {
    if (busy || picked.reach === "OFFLINE") return;
    server = picked;
    error = null;
    const only = users.length === 1 ? users[0] : null;
    if (users.length === 0 || (only && !only.hasPin)) {
      finish(picked, only, null);
    } else if (only) {
      openPin(only);
    } else {
      step = "USERS";
    }
  }

  function pickUser(user: PlexHomeUser) {
    if (!server || busy) return;
    if (user.hasPin) {
      openPin(user);
      error = null;
    } else {
      finish(server, user, null);
    }
  }

  function openPin(user: PlexHomeUser) {
    step = "PIN";
    pinFor = user;
    pinWrong = false;
    enteredPin = "";
  }

  function submitPin() {
    if (!server || !pinFor || busy || enteredPin.trim().length === 0) return;
    finish(server, pinFor, enteredPin.trim());
  }

  /** One step back; false when there is nothing to go back to. */
  function back(): boolean {
    if (busy) return true;
    if (step === "PIN") step = users.length > 1 ? "USERS" : "SERVERS";
    else if (step === "USERS") step = "SERVERS";
    else return false;
    pinFor = null;
    pinWrong = false;
    error = null;
    return true;
  }

  /**
   * `finish`. The shell switches user and connects in one call, so the "Signing in…" step shows
   * straight away unless a PIN is checked, which keeps the PIN step until plex.tv accepts it.
   */
  async function finish(target: PlexServerView, user: PlexHomeUser | null, code: string | null) {
    const job = generation;
    const previous = step;
    busy = true;
    pinWrong = false;
    error = null;
    if (!code) step = "SIGNING_IN";
    try {
      const result = await serversPlexFinish({
        machineId: target.machineId,
        userUuid: user?.uuid ?? null,
        pin: code,
      });
      if (job !== generation) return;
      if (result.status === "wrongPin") {
        busy = false;
        pinWrong = true;
        return;
      }
      onConnected(result.connection);
    } catch (failure) {
      if (job !== generation) return;
      step = previous;
      busy = false;
      if (!isCancelledFailure(failure)) error = asFailure(failure);
    }
  }

  function fail(failure: unknown) {
    if (isCancelledFailure(failure)) {
      busy = false;
      return;
    }
    step = "FAILED";
    busy = false;
    serversLoading = false;
    error = asFailure(failure);
  }

  function close() {
    generation++;
    void serversPlexClose();
  }

  function describeServer(item: PlexServerView): string {
    const owner = item.owned ? t("plex_server_owned") : t("plex_server_shared");
    if (serversLoading) return owner;
    const reach = {
      LOCAL: t("plex_reach_local"),
      REMOTE: t("plex_reach_remote"),
      RELAY: t("plex_reach_relay_detail"),
      OFFLINE: t("plex_reach_offline_detail"),
    }[item.reach];
    return `${owner} · ${reach}`;
  }

  function describeUser(user: PlexHomeUser): string {
    return [
      user.admin || user.restricted
        ? t(user.admin ? "plex_user_admin" : "plex_user_managed")
        : null,
      user.hasPin ? t("servers_has_pin") : null,
    ]
      .filter(Boolean)
      .join(" · ");
  }

  function openAuthPage() {
    if (!authPage) return;
    openExternalUrl(authPage)
      .then(() => (opened = true))
      .catch(() => {});
  }

  $effect(() => {
    // `value.filter(Char::isDigit).take(maxLength)`.
    const cleaned = enteredPin.replace(/\D/g, "").slice(0, MAX_PIN_LENGTH);
    if (cleaned !== enteredPin) enteredPin = cleaned;
  });

  onMount(() => void start());
  onDestroy(close);
</script>

<NuvioModalBottomSheet
  label={t("servers_sign_in_title", "Plex")}
  onDismissRequest={() => {
    if (!busy) onDismiss();
  }}
>
  <div class="sheet">
    {#if step === "CODE"}
      <SheetHeader
        title={t("servers_sign_in_title", "Plex")}
        subtitle={t("plex_sign_in_subtitle")}
      />
      <div class="gap20"></div>
      {#if codePhase === "STARTING"}
        <SignInStatusLine text={t("plex_code_starting")} loading />
      {:else if codePhase === "EXPIRED"}
        <SignInStatusLine text={t("plex_code_expired")} error />
        <div class="gap16"></div>
        <SignInPrimaryButton text={t("plex_new_code")} onclick={() => newCode()} />
      {:else if mode === "BROWSER"}
        <SignInPrimaryButton
          text={t("plex_continue")}
          enabled={authPage !== null}
          onclick={openAuthPage}
        />
        {#if opened}
          <div class="gap12"></div>
          <SignInStatusLine text={t("plex_browser_waiting")} loading />
        {/if}
      {:else if pin}
        <p class="body">{t("plex_code_instructions", LINK_PAGE)}</p>
        <div class="gap12"></div>
        <SignInCodeCard
          shownCode={pin.code}
          copyText={pin.code}
          waiting={t("plex_code_waiting")}
          letterSpacing={6}
        />
      {/if}
      {#if codePhase !== "STARTING"}
        <SignInTextButton
          text={mode === "BROWSER" ? t("plex_use_code") : t("plex_use_browser")}
          onclick={() => newCode(mode === "BROWSER" ? "LINK" : "BROWSER")}
        />
      {/if}
    {:else if step === "SERVERS"}
      <SheetHeader
        title={t("plex_servers_title")}
        subtitle={accountName ? t("plex_servers_subtitle", accountName) : ""}
      />
      <div class="gap16"></div>
      {#if servers.length === 0 && serversLoading}
        <SignInStatusLine text={t("plex_servers_finding")} loading />
      {:else if servers.length === 0}
        <SignInStatusLine text={t("plex_servers_none")} error />
      {:else}
        {#if serversLoading}
          <SignInStatusLine text={t("plex_servers_checking")} loading />
          <div class="gap12"></div>
        {/if}
        <SignInPicker
          items={servers}
          icon="dns"
          key={(item) => item.machineId}
          title={(item) => item.name}
          description={describeServer}
          enabled={(item) => !serversLoading && !busy && item.reach !== "OFFLINE"}
          onPick={pickServer}
        />
      {/if}
      <SignInErrorText text={error ? failureMessage(error) : null} />
    {:else if step === "USERS"}
      <SheetHeader
        title={t("plex_users_title")}
        subtitle={server ? t("plex_users_subtitle", server.name) : ""}
      />
      <div class="gap16"></div>
      <SignInPicker
        items={users}
        icon="person"
        key={(item) => item.uuid}
        title={(item) => item.name}
        description={describeUser}
        enabled={() => !busy}
        onPick={pickUser}
      />
      <SignInErrorText text={error ? failureMessage(error) : null} />
      <SignInTextButton text={t("action_back")} enabled={!busy} onclick={() => void back()} />
    {:else if step === "PIN" && pinFor}
      <!-- `SignInPinStep`. -->
      <SheetHeader title={t("servers_pin_title", pinFor.name)} subtitle={server?.name ?? ""} />
      <div class="gap20"></div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class:wrong={pinWrong}
        onkeydown={(event) => {
          if (event.key === "Enter") submitPin();
        }}
      >
        <SettingsOutlinedTextField bind:value={enteredPin} label={t("servers_pin_hint")} secret enabled={!busy} />
      </div>
      <SignInErrorText text={pinWrong ? t("servers_pin_wrong") : null} />
      <SignInErrorText text={error ? failureMessage(error) : null} />
      <div class="gap20"></div>
      <SignInPrimaryButton
        text={t("servers_connect")}
        enabled={enteredPin.trim().length > 0 && !busy}
        loading={busy}
        onclick={submitPin}
      />
      <SignInTextButton text={t("action_back")} enabled={!busy} onclick={() => void back()} />
    {:else if step === "SIGNING_IN"}
      <SheetHeader title={t("servers_sign_in_title", "Plex")} subtitle="" />
      <div class="gap16"></div>
      <SignInStatusLine text={t("servers_signing_in")} loading />
    {:else if step === "FAILED"}
      <SheetHeader
        title={t("servers_sign_in_title", "Plex")}
        subtitle={t("plex_sign_in_subtitle")}
      />
      <SignInErrorText text={failureMessage(error ?? "FAILED")} />
      <div class="gap20"></div>
      <SignInPrimaryButton text={t("action_retry")} onclick={() => newCode()} />
    {/if}
  </div>
</NuvioModalBottomSheet>

<style>
  /* `sheetPadding` (20) at the sides and bottom; the column scrolls. */
  .sheet {
    display: flex;
    flex-direction: column;
    padding: 0 20px 20px;
    max-height: 80vh;
    overflow-y: auto;
  }

  .gap12 {
    height: 12px;
  }

  .gap16 {
    height: 16px;
  }

  .gap20 {
    height: 20px;
  }

  .body {
    margin: 0;
    color: var(--nuvio-text-secondary);
    font-size: calc(14px * var(--nuvio-font-scale));
    line-height: calc(20px * var(--nuvio-font-scale));
  }

  /* `isError`: the outline turns `error`. */
  .wrong :global(input),
  .wrong :global(input:focus) {
    border-color: var(--nuvio-danger);
  }
</style>
