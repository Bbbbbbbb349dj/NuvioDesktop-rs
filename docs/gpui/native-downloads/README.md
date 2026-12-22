# Native Downloads comparison

These untouched 1024×576 frames compare the native Vulkan offscreen renderer with the
actual packaged 0.1.44-beta Downloads screen through the Linux Compose offscreen
harness. Both use local disposable profiles and synthetic media records, not a redrawn
reference or a real account. Run `tools/reference-app/capture-linux.sh` with
`NUVIO_REFERENCE_CASES=downloads,downloads-actions,downloads-series,downloads-series-detail`
to reproduce the packaged poses. Each comparison manifest records the viewport,
color threshold and 2 px edge budget:

| State | Manifest | Measurement |
| --- | --- | --- |
| One completed 4 B movie, no artwork | [Downloads](compare-downloads.json) | [Metrics](measurements/metrics.json) |
| The covered movie route with its Play, Go to details and Delete sheet | [Actions](compare-actions.json) | [Metrics](measurements-actions/metrics.json) |
| One series representing three 4 B episode records | [Grouped series](compare-series.json) | [Metrics](measurements-series/metrics.json) |
| Season 1 with three numbered entries and no thumbnails | [Season](compare-series-detail.json) | [Metrics](measurements-series-detail/metrics.json) |

All 15 declared anchor checks satisfy the 2 px edge budget. The fractions of pixels
differing by more than 16 in at least one channel are 0.99% (movie list), 1.43% (action
sheet), 0.78% (series list), and 1.20% (season list). These measurements apply only to
the four fixture poses above.

The native route uses the full-window layout (no app rail), toolbar, title summary,
status groups, compact movie rows, series summaries and horizontal episode rows.
Groups are derived from the active profile's actual records by series ID and sorted by
season and episode, without grouping movies into same-named series. Episode actions
operate on the original download ID; completed videos use the guarded local player
handoff, and an owned live episode can pause/resume through the existing transfer
queue. The Downloads folder button resolves only the locally configured managed
directory; it does not use a remote URL, media entry or provider-supplied path.

The native bottom sheet dims and occludes its underlying route, which is not a Tab
target while covered. Escape dismisses one modal level at a time; the action
sheet and irreversible deletion confirmation are separate. The original managed-file
guard remains required before deletion.

Verification with synthetic inputs:

- A real Linux offscreen fixture opens Downloads from Library, uses the overflow
  pointer to open the actions sheet, verifies focus enters it and Tab reaches a sheet
  action without escaping, then dismisses with Escape. It opens the series
  row and verifies that the first displayed episode owns the first overflow action
  even though records are seeded in reverse order. It opens Delete with the actual
  pointer, verifies Escape leaves all files intact and returns to the action sheet,
  then confirms and verifies only the chosen episode file was removed. It remains on
  the same series screen with the two surviving records.
- An independent fixture requests a signed episode from a disposable loopback HTTP
  listener and asserts the exact GET method and path, verifies its scoped season/episode
  metadata, checks the other profile
  did not receive it and the URL token was not persisted, then compares local
  bytes and decodes the offline file via libmpv.
- The unchanged reference poses do not establish parity for the states they do not
  cover. Icon and font details, every transfer/error state, series-wide destructive
  controls, and visual details of the delete confirmation remain unverified. Physical
  window, file-manager, Wayland/X11, macOS and Windows runtime behavior are not
  verified by this fixture. Safe managed deletion is still disabled on Windows.
