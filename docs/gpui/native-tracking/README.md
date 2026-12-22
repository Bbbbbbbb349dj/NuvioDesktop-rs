# Tracking services

Trakt, Simkl and MDBList work here through the release's own code. `apps/desktop-gpui/tracking` compiles
the Tauri modules (`trakt*.rs`, `simkl*.rs`, `mdblist*.rs`, `watch_progress.rs`, `watched.rs`,
`library_membership.rs`, `tracking*.rs`) without changing them, against a small stand-in for the parts
of Tauri they use. A fix in one of those files reaches both apps.

| File | Role |
| --- | --- |
| `tracking/src/lib.rs` | which files are compiled, and the parts of the Tauri app they expect |
| `tracking/src/host.rs` | state, events and the runtime; the account is never reached from here |
| `tracking/src/profile.rs` | `Profile`: what the native app asks of the services |
| `src/services/tracking.rs` | opens the services with the profile and turns their events into `Event` |
| `src/services/tracking/playback.rs` | tells the services what is being played |
| `src/desktop/settings/trackers.rs` | Settings → Services → Tracking |

## What it does

- Signs in with the code of each service, and shows who is connected. The keys of the app are those of
  the build (`TRAKT_CLIENT_ID`, `TRAKT_CLIENT_SECRET`, `SIMKL_CLIENT_ID`, `MDBLIST_CLIENT_ID`); a build
  without them says so on the card.
- Home, Details, the calendar, resuming and the watched marks read the source chosen for progress.
  Without a connection they read Nuvio's own, as the release does.
- Continue Watching uses the release's rows for every source, next episodes included. Marking a card as
  watched and removing it reach the service.
- Playing a title sends a start, a pause and a stop to every connected service, and a stop with a new
  start after a seek to those that ask for it. Closing the window sends the stop too: closing waits for
  it for 3 seconds at most.
- The account sync stays the only part that talks to the Nuvio account.

Sessions, choices and caches are stored where the release stores them, so both apps can read them.

## Not part of it yet

- The Library page by source, the list picker and the rating sheet.
- Marks for titles of a media server do not reach the server.
- Addons that ask for library events hear about saved titles, not about watched marks
  (`services/library_events.rs`).
- The watched threshold is set with two buttons instead of a slider.

## Checks

`cargo test tracking` opens the services over a profile in memory: a series watched elsewhere gets its
next episode, a profile shows the history of the service it chose, and every message of the services
has its text. `services::tracking::playback` covers starts, pauses, seeks, endings, short clips and a
minimised window.

On 2026-12-22 the Windows app was used with made-up servers in place of the three services: signing in
to each, progress and watched marks from Trakt and then from MDBList on Home, resuming at the percentage
of the service, start, pause, seek and stop while playing, closing the window while playing, marking a
card as watched, removing one, hiding an MDBList list, and signing out of Trakt. No real service was
used.
