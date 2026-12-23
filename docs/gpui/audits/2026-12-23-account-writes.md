# Native GPUI app: what it writes to accounts, 2026-12-23

Source audited: `0fba1c97`. Reference: upstream NuvioDesktop `7ecfd69ec` (Compose). Only the audit is done here; no application code is changed.

**Status: interrupted at the first P0, as agreed. One finding so far: 1 P0.** The rest of the audit has not been done; see [What is left](#what-is-left). Nothing in this document says that the parts not listed are right.

How it is checked: the code on both sides, and tests against stand-ins on this computer. No account, key or real service was used, and the app was not started. Baseline before any change: `nuvio-sync`, `nuvio-storage` and `nuvio-trackers` pass; `apps/desktop-gpui` passes (397 tests, 13 ignored).

Severity: P0 damages or deletes data of the account; P1 writes wrong data in common use; P2 the rest. **Confirmed** means that a test shows it; **suspected** says what is missing.

Tests that prove a finding are committed with `#[ignore = "GAW-..."]`, because they fail until it is fixed. Run them with `-- --ignored`.

## GAW-01 (P0, confirmed): MDBList is asked to forget a whole series when one episode changes

**What the person does.** They have MDBList connected in the app (signed in, not only an API key). It does not matter which service keeps the progress. The series is finished: all its released episodes are watched, so it also has the mark of the series itself. Then one of these:

1. They mark one episode as not watched.
2. A new episode airs, and they open the page of the series. They press nothing.

**What happens to the account.** The series is no longer finished, so the app takes the mark of the series off and tells every connected service. For MDBList that request names the series and no episode:

```
POST /sync/watched/remove {"shows":[{"ids":{"imdb":"tt1"}}]}
```

The app itself reads the answer as "every episode of this series is gone" and drops them all from its own copy. The dates and plays of every season are lost there. If Nuvio keeps the progress, nothing in the app shows it: its own history is intact. If MDBList keeps it, the whole series turns to not watched.

The other direction has the same cause: when the last episode is marked, the series is sent as a whole too (`{"shows":[{"ids":…,"watched_at":…}]}` to `/sync/watched`). Whether MDBList then also marks specials, or adds a second play to every episode, is **suspected**: it depends on the service, which was not asked.

**Where.**

- `apps/desktop/src-tauri/src/watched.rs:963-964`: `reconcile_series` takes the mark off with `unmark_with`. It runs after every change of an episode (`toggle_episodes`, line 996) and when a page opens (`apps/desktop-gpui/src/desktop/details.rs:88`, `src/desktop/account_sync.rs:366`).
- `watched.rs:420-426`: `delete_from_targets` hands the items to every connected service.
- `apps/desktop/src-tauri/src/mdblist_tracking.rs:895-926`: `push_watched` and `delete_watched` send them as they are. This is the missing filter. Trakt has it (`trakt_watched.rs:59-79`, `should_sync_to_trakt_history`) and Simkl too (`simkl_tracking.rs:389-396`, `simkl_history_push_items` in `crates/nuvio-trackers/src/simkl/mutations.rs:1654`, whose comment describes the same accident).
- `crates/nuvio-trackers/src/mdblist/services.rs`, `change_history`: removes every episode of the series from the local copy when a show was removed.

**What the original does.** The same, so this is a fault of upstream and not of the port: `WatchedRepository.kt:973-1000` and `1388-1391`, `MdbListWatchedSyncAdapter.kt:57-67`, `MdbListHistoryService.kt:38-48`. The official desktop app has it as well. Upstream filters the mark of a series for Trakt (`TraktHistoryService.kt:163`) and for Simkl (`SimklApplicationAdapters.kt:102-105`), not for MDBList.

**Also in NuvioDesktop-rs:** yes. `watched.rs`, `mdblist_tracking.rs` and `services.rs` are byte for byte the same there (`origin/main` at `ca8dfaf1`).

**Proof.**

- `mdblist::services::tests::one_unmarked_episode_leaves_the_rest_of_its_series_on_mdblist` in `crates/nuvio-trackers`. It sends the two items that `watched.rs` sends for one episode. It fails with the whole-series request and 0 of the 2 other episodes left:

  ```
  cargo test --locked -p nuvio-trackers --lib one_unmarked_episode -- --ignored
  left: ([Object {"ids": Object {"imdb": String("tt1"), "tmdb": Number(1)}}], 0)   right: ([], 2)
  ```

- `2026-12-23-account-writes/gaw-01-end-to-end.patch`: the same from the action of the page to the request, against a stand-in on this computer. It is a patch and not a commit because the address of MDBList cannot be changed from a test: it adds a variable for that, which must not stay in the app. **Do not run the test without the rest of the patch, or it would reach the real service.** It fails for both ways above (`[true, true]`, expected `[false, false]`).

  ```
  git apply docs/gpui/audits/2026-12-23-account-writes/gaw-01-end-to-end.patch
  cd apps/desktop-gpui && cargo test --locked --bin nuvio-gpui gaw_01 -- --nocapture
  ```

**Not checked:** what the real service does with that request. The app and upstream both treat it as the removal of every episode.

**Suggested fix.**

1. Keep the mark of a series out of `push_watched` and `delete_watched` in `mdblist_tracking.rs`: only films, and items with a season and an episode, as for Trakt. The episodes are always sent one by one next to it, so nothing is lost.
2. As a second guard, let `change_history` refuse a removal whose target is a whole show. Tried and taken out again: with it the test above passes, and so do the other 126 tests of MDBList.
3. Enter the deviation in the ledger, port it to NuvioDesktop-rs and report it upstream.

Until then, testers should not connect MDBList in this app.

## What is left

Read, with no finding and no verdict yet: `services/sync.rs` and `sync/`, `nuvio-sync` (session, profiles, settings document, cloud calls), `nuvio-storage`, the stored states of progress and history in `nuvio-trackers`, `older_app.rs`, `services/tracking/playback.rs`.

Not started:

1. First sign-in, and answers that fail half way, with tests of my own.
2. Bad answers (`null`, `[]`, cut JSON, a session that ends) for each domain.
3. Removals: Continue Watching, season, series, profile, and a lost or damaged database.
4. A change of account or profile with changes that were not sent.
5. Two devices, and a wrong clock.
6. Closing the app during a send.
7. Unknown fields inside the settings that are stored as text.
8. Scrobbles, library statuses and lists on Trakt, Simkl and MDBList, and the external player.
9. The calendar, and the marks written by media servers.
