# Account sync

A profile of a registered account keeps itself in step while it is open. Guests and local profiles
send and read nothing. The code is in `services/sync.rs` and `services/sync/`; `desktop/account_sync.rs`
starts it with the profile and shows what it brings.

| Part | Read | Sent |
| --- | --- | --- |
| Settings (`settings_blob.rs` keys) | when the profile opens | each changed setting |
| Service keys (TMDB, MDBList, debrid, AnimeSkip, IntroDB) | when the profile opens | each changed key |
| Library | when the profile opens, then with the activity | pending rows |
| Progress, watched history | when the profile opens, then with the activity | rows changed or removed here |
| Home layout | when the profile opens | order, names, hidden rows and the two switches |
| Collections | when the profile opens | the list |
| Plugin repositories | when the profile opens | the ones added or removed here, over the newest list |
| Media servers, with the sign-in of each | when the profile opens | the list, once one is added, changed or removed |

The activity is read every 15 minutes, and 2.5 seconds after the window returns if it was not read in
the last two minutes. Changes are looked for every half second and sent once a turn passes without a
new one. A failed exchange is tried again after 15 seconds, then after twice as long each time, up to
15 minutes. Leaving the profile, signing out or closing the app sends what is left, for 3 seconds at
most.

Not part of it yet: addons and calendar series. The code and the settings of plugins stay on this
computer, as in the release.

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

## Separate registered add-on test (not a passing result)

[Linux run 51095540799](https://github.com/haaihond/nuvio-gpui/actions/runs/51095540799) on temporary commit `684d89f` built the storage and sync test binaries. Compilation of the GPUI test binary stopped with one compiler error (exit 101), so the eight selected tests did not execute. Cargo's JSON diagnostic was redirected into the runner's temporary file and not retained. The generic log does not identify a source line or establish that login, profile selection, add-on readback or Home catalogs work. The candidate was not merged. It only proposed separate, read-only account metadata, not active providers.

For an already authorized local checkout, omit `--message-format=json` for a normal diagnostic. If a local check also needs machine-readable executable paths, use `--message-format=json-render-diagnostics`: with an offline, dependency-free example on the pinned Cargo version, it preserved the actual Rust error code and line on stderr on failure and emitted one matching test executable as JSON on success. This is a diagnostic fix, not a reconstruction of the lost message. No workflow was rerun or changed.
