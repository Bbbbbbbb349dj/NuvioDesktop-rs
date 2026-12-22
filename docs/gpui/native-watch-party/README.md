# Watch Party playback verification

Exercise the native flow with `apps/desktop-gpui/tools/verify-desktop.sh`.
The `real_desktop_watch_party_two_client_playback` case uses two GPUI windows
and each window’s actual libmpv session. A disposable loopback HTTP endpoint and
the real Rust Party repository handle room creation, preview, join and leave.
An in-process realtime broker relays synthetic voice-free room events; it is
not the production Phoenix transport. The participants independently open the
generated local fixture clip, and the test checks that its path does not appear
in Party RPC bodies.

- An actually loaded host starts the timeline; transient paused/loading state
  does not publish an initial pause.
- Host pause, seek to 18 seconds and resume are applied to the follower’s
  decoder. The locked follower cannot author toggle, resume, seek or speed
  updates or increment the host sequence.
- A disconnected follower pauses and resynchronizes to the host near 38 seconds
  after reconnect. The shared 1.5× rate reaches the follower. Leaving closes
  membership, restores the local 1× rate, and does not end the host room.
- Pending controls are bound to the exact room, membership, public media key
  and local playback generation; the repository rechecks permission before
  committing playback updates. Signed URLs and private server IDs are not sent.

Four Party service regressions also cover permission denial, credentials
revocation, loading-host state and rejecting private/URL-shaped identifiers.
No external accounts, protected content, production realtime service, or native
Windows/macOS runtime were involved in these checks.
