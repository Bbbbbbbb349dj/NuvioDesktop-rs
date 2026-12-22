<script lang="ts">
  import { t } from "./lib/i18n.svelte";

  import { onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import App from "./App.svelte";
  import AuthScreen from "./views/AuthScreen.svelte";
  import ProfileEditScreen from "./views/ProfileEditScreen.svelte";
  import ProfileSelectionScreen from "./views/ProfileSelectionScreen.svelte";
  import { rememberedStartup } from "./lib/profiles/rememberedStartup";
  import NuvioLoadingIndicator from "./lib/NuvioLoadingIndicator.svelte";
import ProfileBackgroundBackdrop from "./lib/profiles/ProfileBackgroundBackdrop.svelte";
import { ensureBackgroundsLoaded } from "./lib/membershipBackgrounds.svelte";
import { membership } from "./lib/membership.svelte";
import BrandWordmark from "./lib/BrandWordmark.svelte";
  import LaunchSplash from "./lib/LaunchSplash.svelte";
  import {
    createContentGenerationDeadline,
    INITIAL_HOME_TIMEOUT_MS,
    showLaunchScreen,
  } from "./lib/home/homeInitialContent";
  import NuvioToastHost from "./lib/toast/NuvioToastHost.svelte";
  import { leaveSession, session, type SessionStatus } from "./lib/session.svelte";
  import { loadTheme } from "./lib/theme";
  import { startCloudEvents } from "./lib/cloud.svelte";
  import { startControllerNavigation } from "./lib/controller.svelte";
  import { installDesktopAppFullscreenShortcut } from "./lib/appFullscreenShortcut";
  import { syncDesktopTrayLabels } from "./lib/desktopTray.svelte";
  import { continueWatchingItems } from "./lib/api";
  import { warmContinueWatching } from "./lib/home/continueWatchingWarm";
  import { playerToggleFullscreen } from "./lib/bridge";
  import {
    ensureNetworkStatusStarted,
    networkStatus,
  } from "./lib/networkStatus.svelte";
  import { profileFailureAction } from "./lib/profiles/profileFailure";
  import {
    loadProfiles,
    parseHexColor,
    profileStore,
    pullProfiles,
    refreshAvatars,
    switchProfile,
    type NuvioProfile,
  } from "./lib/profiles.svelte";

  let failure = $state("");
  let refreshing = false;
  let introPending = $state(
    !(typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches),
  );
  let mainContentReady = $state(false);
  let contentTimedOut = $state(false);
  const contentDeadline = createContentGenerationDeadline(
    INITIAL_HOME_TIMEOUT_MS,
    () => {
      contentTimedOut = true;
    },
    (callback, ms) => window.setTimeout(callback, ms),
    (handle) => window.clearTimeout(handle),
  );

  // `AppGate`: Loading â†’ (Auth) â†’ ProfileSelection / ProfileEdit â†’ Main. `autoSkip` is the gate's
  // `autoSkipProfileSelection`: the picker was opened by startup rather than "Switch Profile".
  type Gate = "loading" | "profiles" | "edit" | "main";
  let gate = $state<Gate>("loading");
  let gateUser = $state<string | null>(null);
  let autoSkip = $state(false);
  let startupUnlockProfileIndex = $state<number | null>(null);
  let selecting = $state(false);
  let editing = $state<NuvioProfile | null>(null);
  let hoverColor = $state<string | null>(null);
  let seenRequests = 0;

  async function restore(): Promise<boolean> {
    if (refreshing) return false;
    refreshing = true;
    const previous = session.status;
    try {
      const next = await invoke<SessionStatus>("auth_status");
      if (previous?.user && !next.user) {
        leaveSession();
        return true;
      }
      session.status = next;
      failure = "";
      if (previous?.retrying && !next.retrying && next.user && !next.user.is_anonymous) {
        void pullProfiles().catch((error) => void profilePullFailure(error));
        void invoke("cloud_foreground").catch(() => undefined);
      }
      return false;
    } catch (error) {
      failure = String(error);
      return false;
    } finally {
      refreshing = false;
    }
  }

  // `installDesktopAppFullscreenShortcuts(window)` for the main window (TST-05).
  onMount(() => installDesktopAppFullscreenShortcut(() => void playerToggleFullscreen()));

  // `DisposableEffect(..., trayOpenLabel, trayQuitLabel)` (`Main.kt:189-195`): again with the language.
  $effect(() => void syncDesktopTrayLabels(t("desktop_tray_open"), t("desktop_tray_quit")));

  onMount(() => {
    startCloudEvents();
    ensureNetworkStatusStarted();
    void restore();
    // `PlatformKeyboardNavigationHost` wraps the whole app, the profile gate included (`App.kt:148`).
    return startControllerNavigation();
  });

  $effect(() => {
    const seconds = session.status?.expiresIn;
    if (seconds == null) return;
    const timer = window.setTimeout(restore, Math.min(2147483647, seconds * 1000));
    const onFocus = () => {
      void (async () => {
        await restore();
        // `requestForegroundPull`: the Rust side checks the session, profile and freshness.
        if (
          gate === "main" &&
          session.status?.user &&
          !session.status.user.is_anonymous &&
          !session.status.retrying
        ) {
          void pullProfiles().catch((error) => void profilePullFailure(error));
          void invoke("cloud_foreground").catch(() => undefined);
        }
      })();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("focus", onFocus);
    };
  });

  // `MainAppContent` network effect: once the app was offline, coming back online pulls the
  // account's activity (signed in) or refreshes the active watch source (signed out), and stays
  // pending until that refresh succeeds.
  let watchSourceReconnectPending = false;
  $effect(() => {
    const condition = networkStatus.condition;
    const retrying = session.status?.retrying === true;
    if (gate !== "main") return;
    untrack(() => {
      if (
        condition === "NoInternet" ||
        condition === "ServersUnreachable" ||
        retrying
      ) {
        watchSourceReconnectPending = true;
        return;
      }
      if (condition !== "Online" || !watchSourceReconnectPending) return;
      const user = session.status?.user;
      if (user && !user.is_anonymous) {
        void (async () => {
          await restore();
          if (!session.status?.user || session.status.retrying) return;
          await pullProfiles().catch((error) => {
            void profilePullFailure(error);
          });
          void invoke("cloud_foreground").catch(() => undefined);
          watchSourceReconnectPending = false;
        })();
      } else {
        void invoke<boolean>("watch_source_refresh_active")
          .then((succeeded) => {
            if (succeeded) watchSourceReconnectPending = false;
          })
          .catch(() => undefined);
      }
    });
  });

  /**
   * ProfileRepository.kt:132-165 / AppGate.kt:246-261 @9419c682c: session-invalid errors
   * sign out (AuthScreen); other failures keep the gate or cached profile list and return to
   * the picker without surfacing an error screen.
   */
  async function profileFailure(source: "state" | "pull" | "switch", error: unknown) {
    console.warn("Profile request failed", error);
    const expired = await restore();
    return profileFailureAction(source, expired);
  }

  async function profilePullFailure(error: unknown) {
    await profileFailure("pull", error);
  }

  /** `handleRememberedStartup`: AppGate.kt @9419c682c. */
  function handleRememberedStartup(profiles: NuvioProfile[]): boolean {
    const state = profileStore.state;
    if (!state) return false;
    const startup = rememberedStartup(
      profiles,
      state.rememberLastProfileEnabled,
      state.hasEverSelectedProfile,
      state.activeProfileIndex,
    );
    if (startup.kind === "None") {
      startupUnlockProfileIndex = null;
      return false;
    }
    if (startup.kind === "Enter") {
      startupUnlockProfileIndex = null;
      void selectProfile(startup.profile);
      return true;
    }
    startupUnlockProfileIndex = startup.profile.profile_index;
    autoSkip = true;
    gate = "profiles";
    return true;
  }

  /** `selectProfile`: switches the data commands, warms what Home's first composition reads
   *  (`warmProfileBoundRepositories`, AppGate.kt:246-261), then shows the main content for it. */
  async function selectProfile(profile: NuvioProfile) {
    selecting = true;
    try {
      await switchProfile(profile.profile_index);
      session.profile = profile.profile_index;
      // TST-31: `ContinueWatchingEnrichmentCache.warm(activeProfileId)`: Home's first render has
      // the Continue Watching rows instead of adding them after it appears.
      await warmContinueWatching(profile.profile_index, (visit) =>
        continueWatchingItems(false, networkStatus.condition === "Online", visit),
      );
      mainContentReady = false;
      gate = "main";
      autoSkip = false;
      startupUnlockProfileIndex = null;
    } catch (error) {
      const action = await profileFailure("switch", error);
      if (action === "showPicker") {
        gate = "profiles";
        autoSkip = false;
      }
    } finally {
      selecting = false;
    }
  }

  /** `enterProfileGate`. */
  async function enterProfileGate(profiles: NuvioProfile[]) {
    if (profiles.length === 0) {
      autoSkip = true;
      gate = "profiles";
      return;
    }
    if (handleRememberedStartup(profiles)) return;
    autoSkip = true;
    if (profiles.length === 1 && !profiles[0].pin_enabled) return selectProfile(profiles[0]);
    gate = "profiles";
  }

  /** The auto-skip effect: when the list changes (pull, create, delete) while the startup picker
   *  shows, skip it for a remembered or single unlocked profile. */
  async function autoSkipCheck() {
    if (!autoSkip || gate !== "profiles" || selecting) return;
    const profiles = profileStore.state?.profiles ?? [];
    if (handleRememberedStartup(profiles)) return;
    if (profiles.length === 1 && !profiles[0].pin_enabled) return selectProfile(profiles[0]);
  }

  async function startGate(user: string) {
    gate = "loading";
    try {
      const state = await loadProfiles();
      await loadTheme().catch(() => undefined);
      void refreshAvatars();
      if (gateUser !== user) return;
      await enterProfileGate(state.profiles);
      if (!session.status?.retrying) {
        void pullProfiles().catch((error) => void profilePullFailure(error));
      }
    } catch (error) {
      const action = await profileFailure("state", error);
      if (action !== "continueGate" || gateUser !== user) return;
      await loadTheme().catch(() => undefined);
      void refreshAvatars();
      // Upstream loadProfiles reads the cache; on a non-session error continue the gate
      // with the cached ProfileState (empty when none) -> picker / create path.
      await enterProfileGate(profileStore.state?.profiles ?? []);
      if (!session.status?.retrying) {
        void pullProfiles().catch((pullError) => void profilePullFailure(pullError));
      }
    }
  }

  // Start the gate once per signed-in user; local mode (no account service) has no profiles.
  $effect(() => {
    const status = session.status;
    const user = status?.configured && status.user ? status.user.id : null;
    untrack(() => {
      if (user === gateUser) return;
      gateUser = user;
      profileStore.state = null;
      if (user) void startGate(user);
    });
  });

  // Keyed like upstream: gate, autoSkip, the list, remember/ever-selected and the active PIN.
  $effect(() => {
    void [gate, autoSkip, profileStore.state];
    untrack(() => void autoSkipCheck());
  });

  // The sidebar stack / floating switcher picked a profile: switch without the picker.
  let seenSwitch = 0;
  $effect(() => {
    const request = profileStore.switchRequest;
    untrack(() => {
      if (!request || request.id === seenSwitch) return;
      seenSwitch = request.id;
      if (gate !== "main" || selecting) return;
      if (request.profile.profile_index === session.profile) return;
      void selectProfile(request.profile);
    });
  });

  // "Switch Profile" (`AppGateController.requestProfileSelection`).
  $effect(() => {
    const requests = profileStore.selectionRequests;
    untrack(() => {
      if (requests === seenRequests) return;
      seenRequests = requests;
      if (gate !== "main") return;
      startupUnlockProfileIndex = null;
      autoSkip = false;
      mainContentReady = false;
      gate = "profiles";
    });
  });

  // `MainAppContent.kt:577-583`: release the launch overlay after 5 s for each content generation
  // (reset on profile switch / main-content reload), even when no rows ever arrive.
  $effect(() => {
    const user = session.status?.user?.id;
    void [gate, selecting, session.profile, user];
    untrack(() => {
      contentTimedOut = false;
    });
    if (gate !== "main" || selecting || !user) {
      contentDeadline.cancel();
      return;
    }
    return contentDeadline.schedule();
  });

  const showLaunch = $derived(
    showLaunchScreen(introPending, gate, selecting, mainContentReady, contentTimedOut),
  );
  const backdropProfile = $derived(
    profileStore.state?.activeProfile ?? profileStore.state?.profiles[0] ?? null,
  );
  const backdropColor = $derived(hoverColor ?? parseHexColor(backdropProfile?.avatar_color_hex));

  // `AvatarRepository`/`ProfileBackgroundRepository` observe membership access changes.
  const membershipAccessKey = $derived(
    `${membership.loaded}:${membership.access.entitlements.join(",")}`,
  );
  let lastMembershipAccessKey = "";
  $effect(() => {
    const key = membershipAccessKey;
    if (key === lastMembershipAccessKey) return;
    lastMembershipAccessKey = key;
    if (!membership.loaded) return;
    void refreshAvatars(true);
    if (membership.access.entitlements.includes("PROFILE_BACKGROUNDS")) {
      void ensureBackgroundsLoaded(true);
    }
  });
</script>

{#if session.status?.configured === false}
  <App />
{:else if session.status?.user}
  {#if gate === "main" && !selecting}
    {#key session.profile}
      <App onInitialContentRendered={() => (mainContentReady = true)} />
    {/key}
  {:else if gate === "edit"}
    <ProfileEditScreen
      profile={editing}
      onBack={() => (gate = "profiles")}
      onSaved={() => (gate = "profiles")}
    />
  {/if}
  {#if showLaunch}
    <!-- `LaunchScreen`: the profile backdrop with the picker, or the wordmark while loading. -->
    <div class="launch">
      {#if !introPending && gate !== "loading"}
        <div class="backdrop"><ProfileBackgroundBackdrop profile={backdropProfile} colorOverride={backdropColor} /></div>
      {/if}
      {#if gate === "profiles" && !selecting && !introPending}
        <div class="content">
          <ProfileSelectionScreen
            startupUnlockProfileIndex={startupUnlockProfileIndex}
            interactionEnabled={!selecting}
            activeProfileIndex={autoSkip ? null : (profileStore.state?.activeProfile?.profile_index ?? null)}
            onBack={autoSkip ? undefined : () => { startupUnlockProfileIndex = null; gate = "main"; }}
            onHoverColorChange={(color) => (hoverColor = color)}
            onProfileSelected={(profile) => void selectProfile(profile)}
            onEditProfile={(profile) => {
              editing = profile;
              gate = "edit";
            }}
            onAddProfile={() => {
              editing = null;
              gate = "edit";
            }}
          />
        </div>
      {:else}
        <div class="content loading">
          {#if introPending}
            <LaunchSplash onFinished={() => (introPending = false)} />
          {:else}
            <BrandWordmark height={49} alt={t("app_brand_name")} />
            <div class="indicator"><NuvioLoadingIndicator /></div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
  <NuvioToastHost />
{:else if session.status || failure}
  <AuthScreen notice={session.status?.notice ?? false} serverError={failure} />
{:else}
  <div class="launch">
    <div class="content loading">
      <BrandWordmark height={44} alt={t("app_brand_name")} />
      <div class="indicator"><NuvioLoadingIndicator /></div>
    </div>
  </div>
{/if}

<style>
  .launch {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: var(--nuvio-bg);
  }

  /* Backdrop fades in over `Motion.cinematicMillis`. */
  .backdrop {
    position: absolute;
    inset: 0;
    animation: fade 700ms both;
  }

  .content {
    position: absolute;
    inset: 0;
    animation: fade 400ms both;
  }

  @keyframes fade {
    from {
      opacity: 0;
    }
  }

  /* `LoadingContent`: 44 dp wordmark, `sectionGap`, then the indicator after a delay. */
  .loading {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
  }

  .indicator {
    margin-top: 24px;
    animation: fade 300ms 700ms both;
  }

</style>
