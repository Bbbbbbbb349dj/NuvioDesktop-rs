# Account sync

A profile of a registered account keeps itself in step while it is open. Guests and local profiles
send and read nothing. The code is in `services/sync.rs` and `services/sync/`; `desktop/account_sync.rs`
starts it with the profile and shows what it brings.

| Part | Read | Sent |
| --- | --- | --- |
| Settings (`settings_blob.rs` keys) | when the profile opens | each changed setting |
| Service keys (TMDB, MDBList, debrid, AnimeSkip, IntroDB) | when the profile opens | each changed key |
| Addons: address, order, name, on or off | when the profile opens | what was changed here, over the newest list |
| Library | when the profile opens, then with the activity | pending rows |
| Progress, watched history | when the profile opens, then with the activity | rows changed or removed here |
| Home layout | when the profile opens | order, names, hidden rows and the two switches |
| Collections | when the profile opens | the list |
| Plugin repositories | when the profile opens | the ones added or removed here, over the newest list |
| Media servers, with the sign-in of each | when the profile opens | the list, once one is added, changed or removed |
| Dates of the calendar | before the addons are asked for dates | the series whose dates were read here |

The activity is read every 15 minutes, and 2.5 seconds after the window returns if it was not read in
the last two minutes. Changes are looked for every half second and sent once a turn passes without a
new one. A failed exchange is tried again after 15 seconds, then after twice as long each time, up to
15 minutes. Leaving the profile, signing out or closing the app sends what is left, for 3 seconds at
most.

The code and the settings of plugins stay on this computer, as in the release.

**Addons.** The account has their addresses, and every computer reads the manifests itself, in the
background: Home fills up as each one answers. The manifests of all addons that are on are read again when
a profile opens (`AddonRepository.initialize`), which also gets those that did not answer the last time.
A profile that uses the addons of the first profile reads that list and never sends one. An addon that
follows what is watched works like the others: the user agreed to it on the device where it was added.

**Calendar.** `calendar.rs` of the fallback app does its own exchange, between what it reads and what it
asks, so it is not a part of `services/sync/`. It is the only included module that gets the account, and
only while the sync of the open profile runs (`Shell::accounts` in `tracking/src/host.rs`).

## What keeps the account safe

- **Nothing is sent before it was read once.** A part whose first read failed sends nothing.
- **Only edits made here are sent.** Each part compares the stored data with what it was at the last
  exchange. What the app writes for itself, such as the rows behind the featured catalogs, does not
  count as an edit of the Home layout.
- **A document is read again before it is replaced.** The server takes settings, keys, Home layout and
  collections as whole documents, with no revision to check. So the newest copy is read first and only
  the edit goes over it: values this app does not know, and changes from another device, stay. The
  release sends its last known copy instead. A change made elsewhere between that read and the send can
  still be lost; that window is one request long.
- **Addons that never got to the account are kept.** The release takes the account's list as it is, so an
  addon that was added while the account could not be reached is lost at the next start. Here the ones the
  account had are remembered, by fingerprint because an address can hold a key, and the others are sent.
  An account without addons does not empty a computer that never exchanged any. Every other change made
  while the account could not be reached gives way to the account's list, as in the release.
- **Media servers follow the release instead.** Their list carries the sign-ins, and the release's own
  code joins two lists and knows which servers were already exchanged. A change made here is sent
  without reading the list again, so of two changes made at the same time the last one stays. When the
  sign-in of a saved server cannot be read, nothing is exchanged: that server would look removed. A
  kind of server that the account refuses stays on this computer.
- **Lost rows are not removals.** When the stored progress or history was reset or could not be read,
  it is read from the account again and nothing is deleted there. A deleted profile ends its sync.
- **Requests belong to the account that opened the profile** (`Accounts::as_user`). If another account
  is signed in by the time a request leaves, it is refused before anything is sent.

When the progress is kept in Trakt, Simkl or MDBList, the account's progress and history are not read,
and marks are not sent. As in the release, the progress itself still is.

## Checks

`cargo test services::sync` runs the parts and the whole worker against a small account server on the
same computer: a new computer, edits on two computers, failed sends, removals, lost rows, a tracking
service, closing the app and signing out. `nuvio-sync` checks that work of one account never sends as
another.

On 2026-12-22 the Windows app was used with a made-up account server: the account's bar, Home order,
names, library and Continue Watching appeared by themselves, a theme change reached the server alone,
another device's title appeared when the window returned, a removal and a watched mark arrived, a title
saved right before closing was sent, a change made while the server was down was sent when it came back,
and an empty second profile sent nothing. On 2026-12-23 a made-up media server of the account appeared on
Home by itself with its sign-in, and a changed switch and its removal reached the account. No real account
was used.

The addons and the calendar were tried the same day on an empty computer: the account's three addons were
there after opening the profile, with the names and the order of the account, Home filled up from them, and
the calendar had a date from the account next to one read here, which reached the account. An addon was then
switched off here after another device had moved them and added one: the account and this computer ended with
both changes, and the open page showed them. After a restart nothing was sent.

## Separate registered add-on test (not a passing result)

[Linux run 51095540799](https://github.com/haaihond/nuvio-gpui/actions/runs/51095540799) on temporary commit `684d89f` built the storage and sync test binaries. Compilation of the GPUI test binary stopped with one compiler error (exit 101), so the eight selected tests did not execute. Cargo's JSON diagnostic was redirected into the runner's temporary file and not retained. The generic log does not identify a source line or establish that login, profile selection, add-on readback or Home catalogs work. The candidate was not merged. It only proposed separate, read-only account metadata, not active providers.

The temporary branch replaced `functional-journeys.yml` only on its own ref. Its simulated
login checked names and enabled states for primary, inherited and independent lists. It
intentionally skipped provider activation. The native sync path now stores the list for
its owner and retrieves enabled manifests. The `journeys` suite in
[Run Tests](../../../.github/workflows/run-tests.yml) exercises the desktop through
a separate set of tests.

Run this regression from `apps/desktop-gpui` with a local loopback socket available.

```sh
cargo test --locked --bin nuvio-gpui switching_between_inherited_and_own_addons_keeps_the_two_lists_separate
```

It checks which profile the client queries, the resulting names and enabled states, and
that switching leaves the independent list intact without sending account changes.
It exercises the sync service directly. A successful result leaves end-to-end sign-in
and live account restoration unverified.
