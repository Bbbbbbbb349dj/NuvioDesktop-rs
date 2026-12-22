# Saved Watched filter and local Watch history

The official Linux 0.1.44-beta package contains watched repositories, provider history
adapters and the Saved Library Watched filter. Its application class inventory has no
standalone Watch History screen or destination. The Tauri fallback likewise exposes
Watched/Unwatched in the vertical **Library → Saved** grid but has no History view.
For that reason, the Saved controls are measured against the actual shipped UI, while
the existing GPUI-only **Library menu → Watch history** entry is treated as an explicit
native extension, not a fictional matched screen.

The Saved vertical grid uses the same canonical poster watched rules for the current
profile. The type and sort controls are above the full-width Watched chip; the dropdown
offers **All**, **Watched**, and **Unwatched**. A cached selected watch provider may
contribute its scoped watched projection; unavailable remote data is not fetched by
this control. Horizontal browsing is unchanged.

The native History route reads the active profile’s existing SQLite playback progress
and watched payloads, with artwork where available, watched or playback status, episode
numbers, media filtering, order, and Details entry points. It does not expose last
stream URLs or credentials. Removing playback progress or unmarking a watched record
requires a confirmation. Unmark removes the individual local mark, not saved titles or
progress; removing progress does not change marks. A changed record is refused
rather than overriding new playback. Removal does not contact Nuvio Sync, Trakt, Simkl
or MDBList; another desktop client's later sync can restore a local-only deletion.

Reference poses render the installed Compose release with an isolated, loopback-only
poster fixture. The modal-free vertical pose uses
`NUVIO_REFERENCE_CASES=library-vertical`; capture the dropdown with a separate run
of `NUVIO_REFERENCE_CASES=library-watched`, so the reference’s remembered layout
does not carry over between poses. History screenshots are native functional evidence
only. No live provider/account data, physical OS desktop, or Windows/macOS runtime
behavior was exercised by these fixtures.

At 1024×576, all nine declared geometry anchors are within 2 px:
[vertical Saved](measurements-vertical/metrics.json) and
[open Watched dropdown](measurements-watched/metrics.json). The dropdown pair has
a remaining pointer-hover color difference on its full-width chip; the shape and
text anchors pass, not pixel equality.

## Verification

From `apps/desktop-gpui`, with the same Vulkan/headless and isolated XDG setup as
`tools/verify-desktop.sh`:

```sh
cargo test --locked --features offscreen-fixtures exact_local_history_removal
cargo test --locked --features offscreen-fixtures real_desktop_history_watched_filter_and_removal -- --ignored --test-threads=1
```

The first test covers separate SQLite profiles, reused episode playback IDs, stale
confirmation, exact deletion and watched-series flags. The second uses a real
renderer with pointer and keyboard dispatch and does not depend on network artwork by default. Set `NUVIO_HISTORY_VISUAL_PROOF=1` for the
optional loopback-only poster used in the paired frames. Both modes write vertical
Library, open Watched filter, local History, and confirmation poses to the disposable
fixture directory.
