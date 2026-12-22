# Native playback activity

Tracking settings offer an opt-in, profile-local playback activity queue,
separate from Continue Watching and normal playback progress. It does not
capture raw URLs, titles, provider headers, tokens, private server bindings
or local paths. Captures contain a validated IMDb ID plus optional season /
episode, event type, timestamp and percentage. A real decoded catalog
playback session must be present; short placeholder and unsuccessful streams,
manual file / downloaded-file playback, and items without public identity are
excluded. Disabling capture clears its queue; Clear keeps capture enabled but
rotates the queue generation so delayed writes cannot recreate deleted rows.

The fallback Trakt scrobble uses direct requests and provider-specific retry
logic. Its existing cloud library queue is not an activity queue. Native
activity is therefore stored in a bounded SQLite outbox (96 events per
unlocked profile, 20-minute eligibility, expired rows removed on next
capture). The shared tracking-media and progress thresholds decide lifecycle
transitions. Start/Pause/Stop observations are independent of normal progress
sampling and use a separate one-writer channel. Repeated states do not produce
duplicate events. This does not implement the fallback's seek-restart logic,
episode remapping, or offline playback lifecycle. If processing falls far
behind and a bounded ingestion buffer fills, capture is best effort; playback
is never stalled by tracking.

No network request is made just by playing media, enabling capture or opening
Settings. Builds configured with the existing Trakt publisher variables offer
a separately confirmed manual send for recent movie events bound to the exact
same saved, identified, unexpired Trakt connection in this profile. That action
uses the shared Trakt movie payload/headers, sends up to 12 eligible items in
their original order, and stops on a failed or changed session. Successful and
409-confirmed items are acknowledged; retry occurs only on another explicit
send. An interrupted or lost response can repeat an event (no claim of
provider-level exactly-once delivery), and Trakt timestamps on receipt. There
is no provider sign-in, token refresh, scope change, live background scrobble,
Trakt episode sending, Simkl sending, or MDBList sending.

## Offline verification

- activity_capture_is_opt_in_bounds_duplicates_and_respects_revocation:
  production ingestion actor and SQLite with generated decoded-player
  snapshots, duplicate start/stop suppression, profile isolation, clear
  generation discard and revocable database scope.
- explicit_trakt_delivery_keeps_failed_item_and_acks_only_same_profile:
  local HTTP shared client and a fake connection, exact movie requests,
  wrong-account exclusion, 503 leaves item in durable order, and retry plus
  409 acknowledgement.

Source parsing is complete. Native coordinated link/test execution and actual
provider account interoperability are not verified here.

**M7 local verification:** native opt-in playback capture stayed profile-scoped, bounded and revocable. The controlled transport test validated ordered requests, retry after a service error and acknowledgment under the correct profile. No real Trakt account, episode scrobble, Simkl or MDBList delivery was tested.
