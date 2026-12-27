# Native GPUI app: what it writes to accounts, 2026-12-23

Source audited: `0fba1c97`. Reference: upstream NuvioDesktop `7ecfd69ec` (Compose). The audit changed no application code; the fixes came after it.

**Status: done, and fixed except GAW-10. 11 findings: 1 P0, 2 P1, 8 P2.** Ten are confirmed by a test and one is suspected. What each fix does is under its heading.

| | Severity | What happens to the account | Only here |
|---|---|---|---|
| [GAW-01](#gaw-01-p0-confirmed-mdblist-is-asked-to-forget-a-whole-series-when-one-episode-changes) | P0 | MDBList forgets a whole series | no |
| [GAW-02](#gaw-02-p1-confirmed-hiding-or-renaming-one-row-mixes-up-the-home-layout) | P1 | The Home rows of all devices change places | **yes** |
| [GAW-03](#gaw-03-p1-confirmed-marking-a-season-marks-the-episodes-already-watched-again) | P1 | Second plays on Trakt, and the old dates are lost | no |
| [GAW-04](#gaw-04-p2-confirmed-editing-a-media-server-removes-one-that-another-device-added) | P2 | A media server disappears | no |
| [GAW-05](#gaw-05-p2-confirmed-progress-that-waited-goes-over-newer-progress) | P2 | Newer progress is replaced by older | **yes** |
| [GAW-06](#gaw-06-p2-confirmed-a-removal-that-could-not-be-sent-is-forgotten-or-comes-too-late) | P2 | Removed titles return, or newer ones go | in part |
| [GAW-07](#gaw-07-p2-confirmed-with-trakt-just-connected-removing-a-card-also-deletes-the-accounts-progress) | P2 | Nuvio's own progress is deleted | **yes** |
| [GAW-08](#gaw-08-p2-confirmed-editing-a-profile-sends-the-list-read-at-the-start) | P2 | Another device's rename is undone, a deleted profile is sent again | no |
| [GAW-09](#gaw-09-p2-confirmed-one-unknown-continue-watching-value-resets-the-others) | P2 | The Continue Watching preferences are reset | no |
| [GAW-10](#gaw-10-p2-confirmed-an-edit-after-an-empty-answer-replaces-what-the-account-had) | P2 | Addons, keys and settings are replaced | in part |
| [GAW-11](#gaw-11-p2-suspected-save-stays-on-when-the-lists-of-a-title-could-not-be-read) | P2 | A title leaves every list | no |

How it is checked: the code on both sides, and tests against stand-ins on this computer. No account, key or real service was used, and the app was not started. Baseline before any change: `nuvio-sync`, `nuvio-storage` and `nuvio-trackers` pass; `apps/desktop-gpui` passes (397 tests, 13 ignored).

Severity: P0 damages or deletes data of the account; P1 writes wrong data in common use; P2 the rest. **Confirmed** means that a test shows it; **suspected** says what is missing.

The tests that prove the findings are in the suites now; only the one of GAW-10 is ignored. Unless it says otherwise they are in `apps/desktop-gpui/src/services/sync/tests/audit.rs`:

```
cd apps/desktop-gpui && cargo test --locked --bin nuvio-gpui -- --ignored tests::audit
cargo test --locked -p nuvio-sync --lib -- --ignored
```

After the audit, with `work/core-sync` merged: `apps/desktop-gpui` 404 passed and 22 ignored (13 of them from before), five times in a row; the three crates pass. "The original" is upstream; its paths are below `composeApp/src/commonMain/kotlin/com/nuvio/app`. NuvioDesktop-rs is `origin/main` at `ca8dfaf1`.

## GAW-01 (P0, confirmed): MDBList is asked to forget a whole series when one episode changes

**Status: fixed in work/core-sync** (`0e9b14aa`). Line numbers are those of `0fba1c97`.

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

- `mdblist::services::tests::one_unmarked_episode_leaves_the_rest_of_its_series_on_mdblist` in `crates/nuvio-trackers`. It sends the two items that `watched.rs` sends for one episode. It passes with the fix. Before it, it failed with the whole-series request and 0 of the 2 other episodes left:

  ```
  cargo test --locked -p nuvio-trackers --lib one_unmarked_episode
  left: ([Object {"ids": Object {"imdb": String("tt1"), "tmdb": Number(1)}}], 0)   right: ([], 2)
  ```

- `2026-12-23-account-writes/gaw-01-end-to-end.patch`: the same from the action of the page to the request, against a stand-in on this computer. It is a patch and not a commit because the address of MDBList cannot be changed from a test: it adds a variable for that, which must not stay in the app. **Do not run the test without the rest of the patch, or it would reach the real service.** Before the fix it failed for both ways above (`[true, true]`, expected `[false, false]`).

  ```
  git apply docs/archive/audits/2026-12-23-account-writes/gaw-01-end-to-end.patch
  cd apps/desktop-gpui && cargo test --locked --bin nuvio-gpui gaw_01 -- --nocapture
  ```

**Not checked:** what the real service does with that request. The app and upstream both treat it as the removal of every episode.

**Suggested fix.**

1. Keep the mark of a series out of `push_watched` and `delete_watched` in `mdblist_tracking.rs`: only films, and items with a season and an episode, as for Trakt. The episodes are always sent one by one next to it, so nothing is lost.
2. As a second guard, let `change_history` refuse a removal whose target is a whole show. Tried and taken out again: with it the test above passes, and so do the other 126 tests of MDBList.
3. Enter the deviation in the ledger, port it to NuvioDesktop-rs and report it upstream.

A version without the fix must not be used with MDBList connected.

## GAW-02 (P1, confirmed): hiding or renaming one row mixes up the Home layout

**Fixed.** Hiding, renaming and following the addons keep every number. A move puts the known rows into the places that known rows had, new ones go to the end, and the rows of other addons stay where they are.

**What the person does.** One of their addons is switched off, or is on and has never been read on this computer (it is down, or its address only works on another one). In Settings they hide or rename any row of another addon.

**What happens to the account.** The rows this computer knows get the numbers 0, 1, 2… again, and the others keep their old ones. The layout of the account is then a mixture: `one, a, b, c, two, three` becomes `one, a, two, b, three, c`. Every device that shows the rows of that addon gets it. Nothing in the app says so, because the missing rows are not listed.

**Where.** `apps/desktop-gpui/src/services/catalog_order.rs:411`: `edit` writes `order` into every known row, for every kind of edit. The rows it does not know are copied as they are (`:384`). `catalog_settings.rs:40-49` leaves out the addons that are off or have no manifest.

**What the original does.** `features/home/HomeCatalogSettingsRepository.kt:287-297` and `516-532`: hiding and renaming change that row alone. Only a move writes the order.

**Also in NuvioDesktop-rs:** no. It keeps the stored order (`apps/desktop/ui/src/lib/homeCatalog.ts:174`).

**Proof.** `an_edited_row_leaves_the_rows_not_known_here_in_their_place`: hide and rename with the addon unread, and hide with the addon off.

**Suggested fix.** For `Enabled`, `Title` and `Follow`, keep the `order` a row has and give one only to rows without it (after the largest one). For a move, put the known rows back into the places that known rows had in the whole stored list, so that the others do not move. `Reset` can stay as it is.

## GAW-03 (P1, confirmed): marking a season marks the episodes already watched again

**Fixed.** Only what is not watched yet is marked, for a season, the previous ones and a whole series. A deviation from upstream.

**What the person does.** They have watched part of a season, and use "Mark season as watched". The same happens with "Mark previous seasons" and with the mark of a whole series.

**What happens to the account.** Every released episode of the group is sent as watched now, also those watched before. Trakt gets a second play for each of them, and no longer shows only the real date. In the Nuvio account the old `watched_at` is replaced. With 2 of 3 episodes watched before, the request to Trakt names 1, 2 and 3, and the dates of 1 and 2 in the account change.

**Where.** `apps/desktop/src-tauri/src/watched.rs:971`: `toggle_episodes` builds the items from all the episodes it was given and calls `mark`. `apps/desktop-gpui/src/services/details.rs:421-437` already knows which ones are watched, and passes the group on.

**What the original does.** The same: `features/watching/application/WatchingActions.kt:202-223` and `features/watched/WatchedRepository.kt:803-835`.

**Also in NuvioDesktop-rs:** yes, `watched.rs` is the same file.

**Proof.** `marking_a_season_leaves_the_episodes_watched_before_as_they_are`, with Trakt played by this computer. That Trakt counts each request as one more play is how its history works; the real service was not asked. Simkl and MDBList get the same items, but their requests were not looked at.

**Suggested fix.** In `toggle_episodes`, when marking, leave out the episodes that the source in use has as watched. Keep `clear_progress` and `reconcile_series` for the whole group. The rewatch action has its own path and is not touched. It is a deviation from the original for the ledger, worth reporting upstream.

## GAW-04 (P2, confirmed): editing a media server removes one that another device added

**Fixed.** The list is read before a change is sent. Servers added elsewhere come in, and the ones removed there go. A server that both have is the one from here, so a name changed on two devices is the last one that was sent. A deviation from upstream.

**What the person does.** The app is open. On another device they add a second media server. Then they switch off, rename or edit the first one here.

**What happens to the account.** The list of this computer replaces the whole list, and the new server is gone from the account and, later, from the other device.

**Where.** `apps/desktop-gpui/src/services/sync/servers.rs:69-79` (`send`) and `:81-88` (`exchange`): once the servers were exchanged, a change is uploaded without reading the account. The servers are read only when a profile opens; `activity` does not include them (`sync.rs:336-352`).

**What the original does.** The same: `core/sync/MediaServerSync.kt:83-88`. **Also in NuvioDesktop-rs:** yes, `cloud.rs:1232-1237`.

**Proof.** `editing_a_media_server_keeps_one_another_computer_added_meanwhile`: the account is left with `["one"]`.

**Suggested fix.** Read before every upload and join with `merge_synced_servers`, which already tells a server added elsewhere from one removed here through `synced_keys`. The edited fields of a server that both have must then come from this computer.

## GAW-05 (P2, confirmed): progress that waited goes over newer progress

**Fixed.** The changes of the account are read before anything that waited is sent, in every periodic exchange and after a failed one.

**What the person does.** They watch something here while the account cannot be reached, and leave the app open. They go on with the same title on another device. Then the connection here returns.

**What happens to the account.** The old position and the old mark are sent before the account is read, and replace the newer ones: position 60 000 of an earlier time goes over 500 000 of a later one.

**Where.** `apps/desktop-gpui/src/services/sync/rows.rs`: `Progress::sync` and `Watched::sync` begin with `send`. After a restart it is right, because `first` reads the account before it sends.

**What the original does.** It sends a row once, when it is saved, and never again later, so it cannot do this. It loses the progress instead. **Also in NuvioDesktop-rs:** no, for the same reason.

**Proof.** `progress_that_waited_does_not_go_over_newer_progress`. The test shows what is sent. Whether the real service keeps the newer row by itself is not known; if it does, nothing is lost.

**Suggested fix.** When rows waited after a failure, read the changes first and send only what is still newer. The merge used when reading already keeps the newer row.

## GAW-06 (P2, confirmed): a removal that could not be sent is forgotten, or comes too late

**Fixed.** Removals are kept with their time until the account has them, also after a restart and when another service keeps the progress by then. A row that is newer than its removal stays.

**What the person does.** They remove a title from Continue Watching, or take a mark off, while the account cannot be reached.

**What happens to the account.**

1. They close the app. On the next start the title and the mark are back here, and the account never lost them.
2. They leave it open and watch the same title on another device. When the connection returns, the removal deletes that newer progress and mark.
3. They change the service that keeps the progress before it was sent. The removal is dropped, as in 1.

The removals are also sent after the additions (`rows.rs`, `send`), so an addition that fails is enough for 1.

**Where.** `apps/desktop-gpui/src/services/sync.rs:131` (`Removals`): what was removed is only in memory and has no date. `rows.rs:218` and `:382` drop it when the source changes.

**What the original does.** It asks once and does not try again (`features/watchprogress/WatchProgressRepository.kt:1543-1557`), so 1 happens there too, and 2 does not. **NuvioDesktop-rs:** the same as the original.

**Proof.** `a_removal_that_could_not_be_sent_is_sent_on_the_next_start` and `a_removal_that_waited_leaves_what_was_watched_since`.

**Suggested fix.** Store the removals with the time they were made, as `library` does with its pending table. Before a removal that waited is sent, read the changes and drop it when the account's row is newer.

## GAW-07 (P2, confirmed): with Trakt just connected, removing a card also deletes the account's progress

**Fixed.** One answer for both, with the default of the release.

**What the person does.** They connect Trakt and leave the tracking settings as they are. Trakt is then the source of Continue Watching, as in the original. They remove a card.

**What happens to the account.** The card goes from Trakt, which is right, and the progress of that title is also deleted from the Nuvio account. After any change in the tracking settings, also to "Trakt", the account keeps it.

**Where.** `apps/desktop-gpui/src/services/continue_watching.rs:99`: `watch_progress_source` answers "Nuvio" when nothing was saved. The services take the default of the original, Trakt (`apps/desktop/src-tauri/src/tracking.rs:43-64`). The sync asks the first one (`sync/rows.rs:47`).

**What the original does.** One answer for both, with Trakt as the default (`features/tracking/TrackingSources.kt:27`), and no deletion while a service keeps the progress (`WatchProgressRepository.kt:1544`). **Also in NuvioDesktop-rs:** no.

**Proof.** `a_card_of_trakt_that_goes_leaves_the_progress_of_the_account`, with and without a saved choice. Only the second fails.

**Suggested fix.** Decode the missing setting (`TrackingSettings::decode(None)`) instead of answering Nuvio, or ask `Profile::progress_source`, so that there is one answer.

## GAW-08 (P2, confirmed): editing a profile sends the list read at the start

**Fixed.** The list is read first. Without it, or without the edited profile in it, nothing is sent. A deviation from upstream.

**What the person does.** With the app open, they rename or delete a profile on another device. Then they edit a different profile here.

**What happens to the account.** All the profiles are sent as they were when the app started: the name goes back, and the deleted profile is in the list again. Whether the service then makes it anew is not known.

**Where.** `crates/nuvio-sync/src/profiles.rs:939` (`save_profile`). `create_profile_result` reads the list first, and is right.

**What the original does.** The same: `features/profiles/ProfileRepository.kt:303-341`. **Also in NuvioDesktop-rs:** yes (`profiles.rs:876` there).

**Proof.** `tests::profiles::editing_a_profile_leaves_what_another_device_did_to_the_others` in `crates/nuvio-sync`.

**Suggested fix.** Read the list first, as for a new profile, and stop when it cannot be read or the edited profile is not in it.

## GAW-09 (P2, confirmed): one unknown Continue Watching value resets the others

**Fixed.** Each field is read by itself, and a change is written over what was stored.

**What the person does.** Another device with a later version stores a value that this one does not know, such as a new way to sort. Here they dismiss a card.

**What happens to the account.** The whole text is read as "nothing saved". The defaults go back with the one card, and the hidden row, the order and all the cards dismissed before are lost on every device.

**Where.** `crates/nuvio-trackers/src/preferences.rs:102-113` (`from_payload`).

**What the original does.** The same: `features/watchprogress/ContinueWatchingPreferencesRepository.kt:89-108`. **Also in NuvioDesktop-rs:** yes, the same file. `set_continue_preference` of the native app edits the stored text and does not have this problem.

**Proof.** `an_unknown_preference_does_not_reset_the_others`.

**Suggested fix.** Read each field on its own, and write a change over the stored object, as `set_continue_preference` does.

## GAW-10 (P2, confirmed): an edit after an empty answer replaces what the account had

**Not fixed.** No known fault makes the service answer like that, and an account that was emptied on purpose looks the same. Its test stays ignored.

**What the person does.** The service answers a read with success and nothing in it. They then change one thing of that kind.

**What happens to the account.** The change is sent as the whole content: one new addon replaces all the others, one key replaces the keys of the other services, one setting replaces the sections this version does not know, one row of Home the unknown fields. **No known fault makes the service answer like that**, and without a change nothing is sent.

**Where.** `apps/desktop-gpui/src/services/sync/addons.rs`, `settings.rs` and `documents.rs`: an answer with nothing in it is taken as an account with nothing in it.

**What the original does.** The same for the addons. **NuvioDesktop-rs:** not compared.

**Proof.** `an_edit_after_an_empty_answer_keeps_what_the_account_had`.

**Suggested fix.** When a part that had content at the last exchange comes back empty, read it again before anything is sent, and believe it only the second time.

## GAW-11 (P2, suspected): Save stays on when the lists of a title could not be read

**Fixed.** Nothing can be chosen or saved until the lists were read. The dialog can be closed and opened again.

**What the person does.** MDBList is connected and has not answered since the app started. They open the lists of a title that is in the library and in lists of Trakt. The dialog shows an error in red and every list without a tick. They tick one and press Save.

**What happens to the account.** Everything without a tick counts as "take it out": the title leaves the library of Nuvio and the lists of Trakt.

**Where.** `apps/desktop-gpui/src/desktop/library_lists.rs:231` sets every list to "not in it"; on an error only the message changes, and `save_lists` (`:306`) sends that. One service that fails is enough to fail the whole read (`apps/desktop/src-tauri/src/library_membership.rs:272-300`).

**What the original does.** The same: `features/details/MetaDetailsScreen.kt:583-606`. **Also in NuvioDesktop-rs:** the shared part is the same file.

**What is missing.** Read in the code and not run: only MDBList can fail this way, and its address cannot be changed from a test.

**Suggested fix.** Keep Save off until the lists were read, and offer to try again.

## Checked, and right

| What | How |
|---|---|
| First sign-in with a full account, with each of the 15 reads failing and then working: nothing is sent and everything arrives | `a_first_sign_in_sends_nothing_whichever_answer_fails` |
| The same with everything that runs in an open profile (services, alerts, Home), and unknown fields in the settings: nothing is sent when the titles have a status. Titles without one get it from the automation, as in the original | `the_whole_app_sends_nothing_on_a_first_sign_in` |
| An account with nothing in it, or a profile deleted elsewhere and made again: nothing is sent, and the old rows here go | `an_account_with_nothing_in_it_gets_nothing_until_something_is_changed` |
| `null`, `[]`, `{}`, `[{}]`, cut JSON, `""` and `0` as the answer to each read: nothing is sent without a change here | `an_odd_answer_alone_changes_nothing_in_the_account` |
| The app closes, or the connection drops, after the account did a write and before the answer: repeating it ends the same for all 11 writes, except the removals of GAW-06 | `a_write_done_but_not_answered_is_repeated_without_harm` |
| A session refused half way: nothing more is sent, and the wiped rows are not taken for removals | `a_session_that_ends_half_way_sends_nothing_more`; the expired token and the rotated one have tests in `nuvio-sync` |
| Sign-out, and another account after it, with changes waiting: they do not reach the next one | the same path, and `work_of_one_account_never_sends_as_another` in `nuvio-sync` |
| Changing profile or leaving it with changes waiting: they are sent, for 3 s at most | read: `Drop for Desktop` calls `leave_account` (`desktop.rs:470`); `the_running_sync_needs_no_button_and_ends_with_the_session` |
| A profile that is deleted sends nothing, and a lost or damaged list of rows is read again and never deleted from the account | existing tests `a_deleted_profile_sends_nothing` and `lost_local_rows_are_read_again_and_never_deleted_from_the_account` |
| A clock a day behind: what is watched here is kept and sent | `a_slow_clock_does_not_undo_what_is_watched_here` |
| Unknown fields and sections survive a change of settings, keys, Home and collections | existing tests, and the comparison in `a_write_done_but_not_answered_is_repeated_without_harm`. GAW-09 is the exception. `trakt_settings_payload` also drops unknown fields when a tracking setting is changed, as in the original |
| Trakt and Simkl never get the mark of a whole series | read: `trakt_watched.rs`, `simkl_history_push_items`. For Trakt also seen in the requests of the tests |
| Changing the source copies no history from one service to another | read: `source_coordinator.rs`, `tracking.rs`. With Trakt and Nuvio also run, with no write |
| A playback that ends, breaks or never starts, and the external player: no false mark and no repeated scrobble found | read: `tracking/playback.rs`, `external_player.rs`, `player_scrobbles` and their tests |
| The library of Nuvio gets no status before the account was read | read: `library_read` and `library_status.rs`, and the test of the whole app |
| The calendar of one account does not reach the next one | read: `Profile::start` clears what is in memory, and the tables go with the session |
| The import from the older app | read: `older_app.rs` refuses while somebody is signed in, and what a guest had is wiped before a sign-in |

## Could not be checked

- What the real Nuvio service does with an older row, a deletion of something newer, or a profile that is sent again. GAW-05, GAW-06 and GAW-08 may be milder than they look from here.
- What MDBList, Simkl and Trakt really do with the requests. Trakt was played by this computer; Simkl and MDBList have a fixed address, so their requests were only read.
- The app itself with its windows: no part of this was done by hand, and no older app's data was imported.
- A computer that is switched off or loses power in the middle of a write to the database.
- Noted and not followed: saving to Simkl before its first read may move the title to "Plan to Watch", and a watched history of more than 4 194 304 characters (some 35 000 marks) reads as empty. Both are also in the original.
