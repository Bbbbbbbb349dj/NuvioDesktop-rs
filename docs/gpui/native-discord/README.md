# Native Discord Rich Presence

The shipping Advanced → Discord section has a single default-off Rich Presence
switch. The GPUI Advanced page has the same opt-in shape, but stores the
choice for the unlocked profile and does not inherit the fallback's global
consent. Enabled playback displays “Watching a movie” or “Watching a series”
for recognized public catalog playback only. It never publishes browsing,
title, episode numbers, dates/timestamps, artwork, source URLs, provider IDs,
credentials, personal metadata, or private media-server/library activity.
Manual/local and downloaded playback do not publish. This is intentionally a
smaller payload than the richer reference release.

The same Rust Discord worker and transport used by the Tauri fallback now sit
in a small GTK-free crate. Native explicit mode starts no worker until the
first permitted decoded, playing frame, never creates a browsing/idle payload,
and sends a null SET_ACTIVITY when presence clears. Pause, end, stop, route
switch, sign-out, profile switch and shutdown remove the current presence.
The fallback keeps its existing richer behavior through the original
nuvio_platform::discord API. On Linux the existing same-user connected-peer
check is maintained using SO_PEERCRED before sending any handshake.

## Verification

- nuvio-discord: explicit_manager_sends_generic_then_null_and_never_opens_idle_transport:
  shared worker with an injected in-process pipe checks an exact generic
  IPC activity and null clear, without a real socket or session.
- nuvio-gpui: native_presence_requires_consent_and_real_public_playback_and_clears
  and native_discord_consent_is_opt_in_and_profile_local: shared native state
  receiver, profile-scoped SQLite consent, pause/resume/end, private source
  rejection and strict payload minimization.
- nuvio-gpui: real_desktop_discord_profile_consent_advanced_route: native
  Vulkan Settings route with actual pointer opt-in/revocation and disposable
  profile storage. There is no playback or IPC in this route fixture.

Source parsing and lockfile structure were checked without Cargo. The tests
above await the coordinated link. Unix-domain socket creation is blocked on
this host, so no host socket or personal Discord client was inspected or
contacted. Native Discord clients on Windows, Linux and macOS remain unverified.

**M8 local verification:** the real native Advanced-route fixture and the shared injected IPC worker fixture both passed. No Discord client, production identity, or physical host was contacted.
