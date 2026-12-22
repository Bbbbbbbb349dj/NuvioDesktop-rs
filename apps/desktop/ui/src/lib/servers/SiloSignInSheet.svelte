<script lang="ts">
  import { t } from "../i18n.svelte";

  import { onDestroy, onMount } from "svelte";
  import NuvioModalBottomSheet from "../NuvioModalBottomSheet.svelte";
  import SettingsOutlinedTextField from "../settings/SettingsOutlinedTextField.svelte";
  import {
    openExternalUrl,
    serversSiloCancelCode,
    serversSiloClearPending,
    serversSiloClose,
    serversSiloFind,
    serversSiloFinish,
    serversSiloPassword,
    serversSiloPending,
    serversSiloPollCode,
    serversSiloProfiles,
    serversSiloResumePending,
    serversSiloStartCode,
    type ServerConnectionView,
    type ServerFailure,
    type SiloCodeEnd,
    type SiloCodeView,
    type SiloFailure,
    type SiloProfile,
    type SiloServer,
    type SiloSignInProblem,
  } from "../api";
  import SheetHeader from "./SheetHeader.svelte";
  import SignInCodeCard from "./SignInCodeCard.svelte";
  import SignInErrorText from "./SignInErrorText.svelte";
  import SignInPicker from "./SignInPicker.svelte";
  import SignInPrimaryButton from "./SignInPrimaryButton.svelte";
  import SignInStatusLine from "./SignInStatusLine.svelte";
  import SignInTextButton from "./SignInTextButton.svelte";
  import { failureMessage, isCancelledFailure } from "./serverUi.svelte";

  // `SiloSignInSheet.kt` with `SiloSignInFlow.kt`. The device code, the token pair and profile
  // tokens stay in the shell.
  let {
    initialAddress = "",
    onConnected,
    onDismiss,
  }: {
    initialAddress?: string;
    onConnected: (connection: ServerConnectionView) => void;
    onDismiss: () => void;
  } = $props();

  type Step =
    | "ADDRESS"
    | "FINDING"
    | "CODE"
    | "PASSWORD"
    | "SIGNING_IN"
    | "PROFILES"
    | "PIN"
    | "FAILED";
  type Phase = "STARTING" | "WAITING" | "EXPIRED" | "DENIED" | "UNAVAILABLE";

  const POLL_MIN_MS = 250;
  const POLL_BACKOFF_MAX_MS = 30_000;
  const CODE_RENEW_FOR_MS = 30 * 60_000;
  const MAX_PIN_LENGTH = 8;

  let step = $state<Step>("ADDRESS");
  let server = $state<SiloServer | null>(null);
  let code = $state<SiloCodeView | null>(null);
  let codePhase = $state<Phase>("STARTING");
  let busy = $state(false);
  let error = $state<ServerFailure | null>(null);
  let problem = $state<SiloSignInProblem | null>(null);
  let profiles = $state<SiloProfile[]>([]);
  let pinFor = $state<SiloProfile | null>(null);
  let pinWrong = $state(false);

  // svelte-ignore state_referenced_locally
  let address = $state(initialAddress);
  let username = $state("");
  let password = $state("");
  let pin = $state("");

  /** Bumped to cancel the running code loop (`codeJob?.cancel()`). */
  let codeGeneration = 0;
  let closed = false;

  const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
  const serverName = $derived(server?.name ?? "Silo");

  function fresh(next: Step) {
    step = next;
    server = null;
    code = null;
    codePhase = "STARTING";
    busy = false;
    error = null;
    problem = null;
    profiles = [];
    pinFor = null;
    pinWrong = false;
  }

  /** `withError`. */
  function withError(failure: unknown) {
    const value = failure as Partial<SiloFailure> | null;
    error = (value?.failure as ServerFailure | undefined) ?? "FAILED";
    problem = value?.problem ?? null;
  }

  function errorText(): string | null {
    switch (problem) {
      case "NOT_SILO":
        return t("silo_error_not_silo");
      case "TEMPORARY_PASSWORD":
        return t("silo_error_temporary_password");
      case "PASSWORD_SIGN_IN_OFF":
        return t("silo_error_password_off");
      case "TOO_MANY_TRIES":
        return t("silo_error_too_many_tries");
      default:
        return error ? failureMessage(error) : null;
    }
  }

  /** `start`: picks up a code that was still waiting for approval when the app was closed. */
  async function start() {
    const saved = await serversSiloPending().catch(() => null);
    if (!saved || saved.expiresAtMs <= Date.now()) {
      void serversSiloClearPending();
      return;
    }
    fresh("FINDING");
    let found: SiloServer;
    try {
      found = await serversSiloFind(saved.address);
    } catch {
      void serversSiloClearPending();
      fresh("ADDRESS");
      return;
    }
    const resumed = await serversSiloResumePending().catch(() => null);
    if (closed || !resumed) {
      fresh("ADDRESS");
      return;
    }
    fresh("CODE");
    server = found;
    code = resumed;
    codePhase = "WAITING";
    const job = ++codeGeneration;
    void runCode(job, resumed);
  }

  async function find() {
    if (address.trim().length === 0 || step === "FINDING") return;
    fresh("FINDING");
    let found: SiloServer;
    try {
      found = await serversSiloFind(address);
    } catch (failure) {
      fresh("ADDRESS");
      withError(failure);
      return;
    }
    fresh("CODE");
    server = found;
    if (found.codeSignIn) startCode();
    else if (found.passwordSignIn) usePassword();
    else codePhase = "UNAVAILABLE";
  }

  function backToAddress() {
    if (busy) return;
    withdrawCode();
    codeGeneration++;
    fresh("ADDRESS");
    address = initialAddress;
  }

  function newCode() {
    if (!server) return;
    step = "CODE";
    error = null;
    problem = null;
    startCode();
  }

  function useCode() {
    if (!server?.codeSignIn || busy) return;
    if (!code || codePhase !== "WAITING") {
      newCode();
    } else {
      step = "CODE";
      error = null;
      problem = null;
    }
  }

  function usePassword() {
    if (!server?.passwordSignIn) return;
    step = "PASSWORD";
    busy = false;
    error = null;
    problem = null;
  }

  /** The shell withdraws a code still waiting before it asks for a new one. */
  function startCode() {
    const job = ++codeGeneration;
    code = null;
    codePhase = "STARTING";
    void runCode(job, null);
  }

  /** Codes that run out unseen are replaced for a while; one someone opened is not. */
  async function runCode(job: number, first: SiloCodeView | null) {
    const startedAt = Date.now();
    let next = first;
    for (;;) {
      let current = next;
      if (!current) {
        try {
          current = await serversSiloStartCode();
        } catch (failure) {
          if (job !== codeGeneration) return;
          const value = failure as Partial<SiloFailure> | null;
          codePhase = value?.failure === "NOT_FOUND" ? "UNAVAILABLE" : "EXPIRED";
          withError(failure);
          return;
        }
        if (job !== codeGeneration) return;
      }
      next = null;
      code = current;
      codePhase = "WAITING";
      error = null;
      problem = null;
      let opened = false;
      const end = await awaitCode(job, current, () => (opened = true));
      if (job !== codeGeneration || end === "STALE") return;
      if (end !== null) void serversSiloClearPending();
      if (end === null) return;
      if (end === "EXPIRED") {
        if (opened || Date.now() - startedAt >= CODE_RENEW_FOR_MS) {
          codePhase = "EXPIRED";
          return;
        }
        await serversSiloCancelCode().catch(() => {});
        if (job !== codeGeneration) return;
        continue;
      }
      codePhase = end === "USED" ? "EXPIRED" : "DENIED";
      return;
    }
  }

  /**
   * `null` once approved (and handed on), otherwise why the code ended. A failed check is
   * retried, more slowly, until the code runs out.
   */
  async function awaitCode(
    job: number,
    current: SiloCodeView,
    onOpened: () => void,
  ): Promise<SiloCodeEnd | null | "STALE"> {
    let waitMs = 0;
    let backoffMs = current.pollEveryMs;
    let deadline = current.expiresAtMs;
    for (;;) {
      if (waitMs > 0) await sleep(Math.min(waitMs, Math.max(deadline - Date.now(), POLL_MIN_MS)));
      if (job !== codeGeneration) return "STALE";
      if (Date.now() >= deadline) return "EXPIRED";
      let status;
      try {
        status = await serversSiloPollCode();
      } catch {
        waitMs = backoffMs;
        backoffMs = Math.min(backoffMs * 2, POLL_BACKOFF_MAX_MS);
        continue;
      }
      if (job !== codeGeneration) return "STALE";
      backoffMs = current.pollEveryMs;
      if (status.status === "waiting") {
        deadline = Math.max(deadline, status.expiresAtMs);
        if (status.opened) onOpened();
        waitMs = status.pollAfterMs;
      } else if (status.status === "approved") {
        await signedIn(true);
        return null;
      } else {
        return status.reason;
      }
    }
  }

  async function signInWithPassword() {
    if (!server || busy || username.trim().length === 0 || password.length === 0) return;
    const typed = password;
    password = "";
    busy = true;
    error = null;
    problem = null;
    try {
      await serversSiloPassword(username.trim(), typed);
    } catch (failure) {
      busy = false;
      withError(failure);
      return;
    }
    await signedIn(false);
  }

  async function signedIn(fromCode: boolean) {
    if (!fromCode) {
      withdrawCode();
      codeGeneration++;
    }
    step = "SIGNING_IN";
    busy = true;
    error = null;
    problem = null;
    let found: SiloProfile[];
    try {
      found = await serversSiloProfiles();
    } catch (failure) {
      fail(failure);
      return;
    }
    if (closed) return;
    profiles = found;
    const only = found.length === 1 ? found[0] : null;
    if (only && !only.hasPin) {
      await finish(only, null);
    } else if (only) {
      openPin(only);
      busy = false;
    } else {
      step = "PROFILES";
      busy = false;
    }
  }

  function openPin(profile: SiloProfile) {
    step = "PIN";
    pinFor = profile;
    pinWrong = false;
    pin = "";
  }

  function pickProfile(profile: SiloProfile) {
    if (busy) return;
    if (profile.hasPin) {
      openPin(profile);
      error = null;
    } else {
      void finish(profile, null);
    }
  }

  function backToProfiles() {
    if (busy || profiles.length < 2) return;
    step = "PROFILES";
    pinFor = null;
    pinWrong = false;
    error = null;
  }

  /**
   * `submitPin`. The shell checks the PIN and connects in one call, so a failure after a right PIN
   * shows on the PIN step instead of the failed step.
   */
  async function submitPin() {
    if (!pinFor || busy || pin.trim().length === 0) return;
    busy = true;
    pinWrong = false;
    error = null;
    try {
      const result = await serversSiloFinish({ profileId: pinFor.id, pin: pin.trim() });
      if (result.status === "wrongPin") {
        busy = false;
        pinWrong = true;
        return;
      }
      onConnected(result.connection);
    } catch (failure) {
      busy = false;
      if (isCancelledFailure(failure)) return;
      withError(failure);
    }
  }

  async function finish(profile: SiloProfile, profilePin: string | null) {
    step = "SIGNING_IN";
    busy = true;
    error = null;
    try {
      const result = await serversSiloFinish({ profileId: profile.id, pin: profilePin });
      if (result.status === "connected") onConnected(result.connection);
    } catch (failure) {
      if (isCancelledFailure(failure)) {
        busy = false;
        return;
      }
      void serversSiloClose(false);
      fail(failure);
    }
  }

  function withdrawCode() {
    if (!server || !code || codePhase !== "WAITING") return;
    code = null;
    void serversSiloCancelCode();
  }

  function fail(failure: unknown) {
    if (isCancelledFailure(failure)) {
      busy = false;
      return;
    }
    step = "FAILED";
    busy = false;
    withError(failure);
  }

  function describeProfile(profile: SiloProfile): string {
    return [profile.isChild ? t("silo_profile_kids") : null, profile.hasPin ? t("servers_has_pin") : null]
      .filter(Boolean)
      .join(" · ");
  }

  $effect(() => {
    // `value.filter(Char::isDigit).take(maxLength)`.
    const cleaned = pin.replace(/\D/g, "").slice(0, MAX_PIN_LENGTH);
    if (cleaned !== pin) pin = cleaned;
  });

  onMount(() => void start());
  onDestroy(() => {
    // `stop`: a waiting code stays saved for next time.
    closed = true;
    codeGeneration++;
    void serversSiloClose(false);
  });

  function enterTo(action: () => void) {
    return (event: KeyboardEvent) => {
      if (event.key === "Enter") action();
    };
  }
</script>

<NuvioModalBottomSheet
  label={t("servers_sign_in_title", serverName)}
  onDismissRequest={() => {
    if (busy) return;
    // `close`: the user left, so a code still waiting is withdrawn.
    closed = true;
    codeGeneration++;
    void serversSiloClose(true);
    onDismiss();
  }}
>
  <div class="sheet">
    {#if step === "ADDRESS" || step === "FINDING"}
      <SheetHeader title={t("servers_sign_in_title", "Silo")} subtitle={t("silo_address_subtitle")} />
      <div class="gap20"></div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div onkeydown={enterTo(() => void find())}>
        <SettingsOutlinedTextField
          bind:value={address}
          label={t("servers_address")}
          enabled={step !== "FINDING"}
        />
      </div>
      <SignInErrorText text={errorText()} />
      <div class="gap20"></div>
      <SignInPrimaryButton
        text={step === "FINDING" ? t("silo_finding") : t("action_continue")}
        enabled={address.trim().length > 0 && step !== "FINDING"}
        loading={step === "FINDING"}
        onclick={() => void find()}
      />
    {:else if step === "CODE" && server}
      <SheetHeader title={t("servers_sign_in_title", server.name)} subtitle={t("silo_code_subtitle", server.name)} />
      <div class="gap20"></div>
      {#if codePhase === "STARTING"}
        <SignInStatusLine text={t("silo_code_starting")} loading />
      {:else if codePhase === "UNAVAILABLE"}
        <SignInStatusLine text={t("silo_code_unavailable")} error />
      {:else if codePhase === "EXPIRED" || codePhase === "DENIED"}
        <SignInStatusLine
          text={codePhase === "DENIED" ? t("silo_code_denied") : t("silo_code_expired")}
          error
        />
        <div class="gap16"></div>
        <SignInPrimaryButton text={t("silo_new_code")} onclick={newCode} />
      {:else if code}
        {@const current = code}
        <SignInPrimaryButton
          text={t("silo_approve_in_browser")}
          onclick={() => void openExternalUrl(current.linkWithCode).catch(() => {})}
        />
        <div class="gap16"></div>
        <p class="body">
          {t("silo_code_instructions", current.link)}
        </p>
        <div class="gap12"></div>
        <SignInCodeCard
          shownCode={current.shownCode}
          copyText={current.userCode}
          waiting={t("silo_code_waiting")}
        />
      {/if}
      <SignInErrorText text={errorText()} />
      {#if server.passwordSignIn}
        <SignInTextButton text={t("silo_use_password")} enabled={!busy} onclick={usePassword} />
      {/if}
      <SignInTextButton text={t("action_back")} enabled={!busy} onclick={backToAddress} />
    {:else if step === "PASSWORD" && server}
      <SheetHeader title={t("servers_sign_in_title", server.name)} subtitle={t("silo_password_subtitle", server.name)} />
      <div class="gap20"></div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="fields" onkeydown={enterTo(() => void signInWithPassword())}>
        <SettingsOutlinedTextField bind:value={username} label={t("servers_username")} enabled={!busy} />
        <SettingsOutlinedTextField bind:value={password} label={t("servers_password")} secret enabled={!busy} />
      </div>
      <SignInErrorText text={errorText()} />
      <div class="gap20"></div>
      <SignInPrimaryButton
        text={t("servers_connect")}
        enabled={username.trim().length > 0 && password.length > 0 && !busy}
        loading={busy}
        onclick={() => void signInWithPassword()}
      />
      {#if server.codeSignIn}
        <SignInTextButton text={t("silo_use_code")} enabled={!busy} onclick={useCode} />
      {/if}
      <SignInTextButton text={t("action_back")} enabled={!busy} onclick={backToAddress} />
    {:else if step === "PROFILES"}
      <SheetHeader title={t("silo_profiles_title")} subtitle={serverName} />
      <div class="gap16"></div>
      <SignInPicker
        items={profiles}
        icon="person"
        key={(item) => item.id}
        title={(item) => item.name}
        description={describeProfile}
        enabled={() => !busy}
        onPick={pickProfile}
      />
      <SignInErrorText text={errorText()} />
    {:else if step === "PIN" && pinFor}
      <!-- `SignInPinStep`. -->
      <SheetHeader title={t("servers_pin_title", pinFor.name)} subtitle={serverName} />
      <div class="gap20"></div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class:wrong={pinWrong} onkeydown={enterTo(() => void submitPin())}>
        <SettingsOutlinedTextField bind:value={pin} label={t("servers_pin_hint")} secret enabled={!busy} />
      </div>
      <SignInErrorText text={pinWrong ? t("servers_pin_wrong") : null} />
      <SignInErrorText text={errorText()} />
      <div class="gap20"></div>
      <SignInPrimaryButton
        text={t("servers_connect")}
        enabled={pin.trim().length > 0 && !busy}
        loading={busy}
        onclick={() => void submitPin()}
      />
      {#if profiles.length > 1}
        <SignInTextButton text={t("action_back")} enabled={!busy} onclick={backToProfiles} />
      {/if}
    {:else if step === "SIGNING_IN"}
      <SheetHeader title={t("servers_sign_in_title", serverName)} subtitle="" />
      <div class="gap16"></div>
      <SignInStatusLine text={t("servers_signing_in")} loading />
    {:else if step === "FAILED"}
      <SheetHeader title={t("servers_sign_in_title", serverName)} subtitle="" />
      <SignInErrorText text={errorText() ?? failureMessage("FAILED")} />
      <div class="gap20"></div>
      <SignInPrimaryButton text={t("action_retry")} onclick={backToAddress} />
    {/if}
  </div>
</NuvioModalBottomSheet>

<style>
  .sheet {
    display: flex;
    flex-direction: column;
    padding: 0 20px 20px;
    max-height: 80vh;
    overflow-y: auto;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: 12px;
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

  .wrong :global(input),
  .wrong :global(input:focus) {
    border-color: var(--nuvio-danger);
  }
</style>
