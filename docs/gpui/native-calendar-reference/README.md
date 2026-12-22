# Calendar desktop reference coverage

## Release, not a reconstruction

Pinned official NuvioDesktop Linux x86_64 0.1.44-beta .deb
`f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c`,
source tag commit `e0625970a7e5770780c90afb5daf435492607394`.
The harness mounts the actual packaged `CalendarWideLayout` and
`CalendarCompactLayout`, including actual `CalendarPage`, `MonthPanel`,
`CalendarCompactLayout` and episode card/rows. Their parent `CalendarScreen`
selects these respective landscape branches above/below the 600dp shortest
dimension. No controls/drawing algorithms are recreated in the release harness.
The real packaged Calendar projection builder receives one synthetic saved series,
S1E2 “A new episode” on Dec 21 at 12 UTC, and a frozen today of Dec 20, 2026.
The calendar starts Sunday (en-US), theme default White, AMOLED off, no artwork
or watched metadata. The route-level network refresh is not run in this
isolated reference; viewport and state are frozen deliberately. Screens are
unaltered output of the official Compose painter.

| State | Viewport | What is measured |
| --- | --- | --- |
| Month today selected | 1024×760 | Header/month ink, first full final row cell, day pane and text, mode icon |
| Month Dec 21 selected | 1024×760 | Same structure, selected-day episode placeholder and title |
| Agenda | 1024×760 | Date badge, flat-color part of the 247×140 card, title and mode icon |
| Compact Month | 1024×576 | Month rather than Calendar in toolbar, Sunday/first final row cell, second-pane date, mode |
| Compact Agenda | 1024×576 | Header, date badge, 104×59 episode placeholder, episode title and mode |
| Completed empty | 1024×760 | Header, empty panel and mode; explanatory wording intentionally differs |

Raw originals and SHA256SUMS are in `release/`; measured release boxes are
in `release/REFERENCE-MEASUREMENTS.json`. Key examples (maxima exclusive):
full title ink [73,18,241,49], wide day pane [688,74,1008,742];
compact row art [80,82,184,141]. For flat or gradient regions the script
reports exact-color **runs**, not full card geometry unless the fill itself is
flat. It reports null for missing anchor ink and ROI RGB-fraction above 16,
never a whole-screen pass. No code transforms or overwrites screenshot files.

## Notifications policy, not a comparable view

The actual pinned desktop JVM reports `AppFeaturePolicy.notificationsEnabled=false`
(`release/notifications-policy.txt`). The attempted `SettingsScreen` request is
redirected to eligible root content (`notifications-policy.png`); the ineligible
mobile/shared Notifications controls are not force-mounted and that PNG is
**not** a Notifications screenshot. GPUI in-app alerts are a deliberate native
extension; the flag does not enable OS/system notifications, and the scoped
functional fixture independently protects the saved device-alert preference.

## Native comparison and verification status

The prior GPUI screenshots under `pre-tune/` are untouched M12-era fixture
outputs. Native title ink on the old 1024×760 Month screen is [101,88,230,109],
compared with release [73,18,241,49]. The old shell renders the rail and a
standalone Back strip; the wide panel is missing, and six fixed 54px rows
replace five flexible rows. Those older pictures were produced using Dec 21
as runtime today (release freeze Dec 20), so do not score complete pixel similarity.
Prior Agenda and Notifications raw outputs are kept as diagnostic/functional-only.

`calendar-native-staged.patch` owns the Calendar screen only, adding a genuine
full-window Calendar route and dedicated Back/mode actions without the Library
rail/generic Back; measured responsive geometry, month-grid row handling, active
day/Today and next-release navigation, and restored wide-card vs compact-row
Agenda presentation. GPUI retains explicit refresh, local calendar/provider
policy, error disclosure and existing in-app alerts (which are not an upstream
desktop feature). It does not claim release fullscreen-button parity, localized
date skeleton coverage beyond the measured locale, poster art, initial agenda
scroll-to-today, portrait layout or OS notifications. Native painter fixture
state is synthetic; old loopback fixture remains the service integration test.

The initial patches passed `git apply --check` before candidate integration.
Run these two ignored tests from the linked GPUI offscreen binary in an
isolated output/config/cache root:
`real_desktop_calendar_reference_states` and `real_desktop_calendar_and_notifications`.
The first renders the real app view/router at both dimensions, uses pointer
day selection and mode switch and asserts Back to Library. Save its raw native
images and run:

```sh
python3 apps/desktop-gpui/tools/reference-app/compare-calendar.py \
  docs/gpui/native-calendar-reference/release /path/to/actual/native-fixture-dir
```

Regenerate actual release fixtures with the staged patch/isolated harness:

```sh
NUVIO_REFERENCE_CASES=calendar-month,calendar-month-selected,calendar-agenda,calendar-compact-month,calendar-compact-agenda,calendar-empty,notifications-policy \
    bash harness/capture-linux.sh OUT /path/to/pinned.deb /path/to/pinned-compiler-cache
python3 harness/compare-calendar.py OUT
```

The packaged Settings route may try its background watch-party availability
feature via the harness's denied loopback proxy; no external host was contacted,
no account credentials used and no provider/session write was made.

## Review criteria and footprint

A paired state must use the exact pinned original hash and a separately rendered
native PNG at the stated viewport; a missing, wrong-size, linked or substituted
file is rejected. Compare known geometry (right pane, grid tiles, placeholder and
card) against the 2px aim; evaluate scoped typography/icon ink separately.
Look for date-specific action behavior: Today and December both start in Month,
click Dec 21 to see its real S1E2, toggle Agenda to the same entry, and Back must
return to Library. The top-level functional fixture verifies an explicit loopback
refresh and native-only alert flag persistence independently. The empty view
must not fabricate an episode or mask loading/error states. The optional release-frame command enforces the measured ±2px
per-edge budget strictly, without replacing reported pixel differences with an
overall parity assertion.

Bounded footprint: four tiny native SVGs (955 bytes), no third-party
dependency. Only those SVGs are bundled into the executable; the comparison evidence
and tools are repository data. The renderer paginates Agenda at 14 day groups
and operates on the existing selected-profile cache and requested refresh.
Original data = exact package digest above, fixed US/UTC Dec 20/21 fixture, and
`release/SHA256SUMS`; baseline-native data independently hashed in
`pre-tune/SHA256SUMS`. Device notification policy remains a separate desktop
capability check, not one of the visual pairs.

### First linked M12 measurement and tune

First actual linked binary `81cc71ba3b155e11`: both Calendar tests passed
(including pointer selecting Dec 21, mode switch and Back to Library). The
fresh same-state output predates the tuning below. See
`FIRST-NATIVE-MEASUREMENTS.json`; this machine evidence contains both paired
SHA lists. Wide Month right pane and first final-row tile, selected episode
placeholder, compact first final-row tile, and six mode-glyph boxes matched
exactly. Agenda wide card’s flat-color area was 2px short. Largest measured
structural mismatch was the empty card’s bottom edge +10px; largest typography
offsets were −4px on wide title start and +4px on compact weekdays/panel
heading. The Back/Refresh assets used SVG currentColor through the raster
loader, producing a black-on-dark icon; Back remained pointer-clickable but
was not visibly readable. The Next release outline also expanded to the full
content width. These are recorded, not waived. A narrow candidate change now
uses explicitly tinted vector icons, keeps selection ring out of layout,
constrains the Next chip, aligns compact panes, and adjusts title and
empty-panel type/geometry. The second coordinated run verifies it below.

### Tuned M12 acceptance

Both fixtures passed again in 7.33s in M12’s second coordinated run. Exact GTK-free
GPUI test executable digest SHA-256 `a6cf13dcbbb5cd88664306af0398ecbb71d504497720db0815d244e318c047df`;
Calendar renderer source digest SHA-256 `99f882b7bb07b75ffb04c1dc68e02a3c295f96500212ccc7bb09f21c9c2ec16b`.
All **37 of 37 measured element boxes are within ±2 px per edge**, **16 exact**.
Nothing was widened or excluded from the initial declared criteria. The restored Back
glyph is present at all six states and within 1px. Wide and compact Next button
frames are both within 1px; the empty card is now exact.

| State | Bounds within 2px | Exact | Largest per-ROI >16 RGB difference |
| --- | ---: | ---: | ---: |
| Month | 8/8 | 4 | 18.247% |
| Month selected | 7/7 | 3 | 18.247% |
| Agenda | 5/5 | 1 | 16.195% |
| Compact Month | 7/7 | 4 | 16.064% |
| Compact Agenda | 6/6 | 2 | 17.324% |
| Empty | 4/4 | 2 | 16.195% |

These per-ROI maxima mostly reflect font shape/raster differences rather than
displacement. The selected-day episode art placeholder is pixel-identical in
the measured region; this does not extend to its text or full screen. Keeping
Refresh as an explicit native action still differs from the original toolbar.
No whole-image, alternate brand/font/locale, poster art, device-notification
or desktop-platform parity is claimed. Untouched output and digests:
`verified-native/SHA256SUMS`; specific boxes and RGB differences:
`verified-native/MEASUREMENTS.json`. `test_calendar_matrix.py` checks the verified
positive pair, a deliberately erased Back anchor, and a real four-pixel movement
in disposable copies (negative cases do not become evidence).
