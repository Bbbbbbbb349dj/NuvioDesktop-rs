# Login, profile selection and startup across window sizes

**Scope:** an idle, link-enabled English sign-in form, the startup wait component, and a synthetic profile picker. This is **not** a successful login test, a current installed executable, or whole-screen parity. The starting native commit was `41a059fe4fd58083299ca412977bb54eb2716d7e`.

## What changed

- Small sign-in windows now reserve 30 logical pixels at either side before applying the 342 px content cap; the bottom scroll margin is 40 px. At 360 × 640 the old form was 342 px wide and its primary action sat 23 px too high. The new form is 300 px wide; the wrapped subtitle and primary action now occupy the same vertical positions as the release. On split screens the heading gap no longer scales with the viewport. The native form remains scrollable on short screens.
- The compact picker now always lays profiles out in pairs below 768 px. An odd last profile stays in the first column. The scroll content includes the actual rows, Manage button and bottom margin instead of forcing the entire column into the viewport. On larger screens a short row stays centered while an overflowing row scrolls from the first card to the last. The heading, Add, Manage and Done use existing translated release resources. No account data, PIN, editor, selection or add-on service implementation changed in this milestone.

## What was measured

The [optional offline reference tool](../../apps/desktop-gpui/tools/reference-account-aspects/README.md) runs the **actual public 0.1.44-beta release components**. The clean replay reproduced 53/53 original PNG hashes, including compact scrolling and Manage/Done. Captures used synthetic profiles and no network. The paired GPUI captures used the production layout code, current brand helper and current font-selection policy, with installed Inter. The component adapters supplied controlled state, not an actual cloud session; the auth adapter used empty field placeholders. No original/private screenshots, font files, packaged JARs or test accounts are bundled here.

### Idle Sign In

Bounds are inclusive solid-fill pixels of the primary button (RGB 245,245,245), measured at scale 1. “Different” is the fraction of all frame pixels with a >16 difference in any RGB channel. This is diagnostic, not a whole-screen pass.

| Window | Original x0,y0–x1,y1 | Native x0,y0–x1,y1 | Worst edge | Different |
| --- | --- | --- | ---: | ---: |
| 1280×720 (16:9) | 856,322–1210,381 | 856,320–1210,379 | 2 px | 4.456% |
| 1280×800 (16:10) | 856,362–1210,421 | 856,360–1210,419 | 2 px | 4.020% |
| 1024×768 (4:3) | 628,350–959,405 | 628,348–959,403 | 2 px | 4.721% |
| 1680×720 (21:9) | 1158,325–1594,398 | 1158,326–1594,399 | 1 px | 4.049% |
| 2560×720 (32:9) | 1888,325–2463,398 | 1888,326–2463,399 | 1 px | 2.917% |
| 700×576 (compact) | 179,420–520,473 | 179,420–520,473 | 0 px | 2.961% |
| 360×640 (phone-width) | 30,443–329,496 | 30,443–329,496 | 0 px | 5.777% |

A real native wheel event moved the primary button top from y443 to y284 at 360×640 and exposed the lower controls. Both the old and new implementations are scrollable on small windows. Native pointer switching Sign Up → Sign In worked without a request at 1680×720 and 360×640; at 1024×576 and 1680×720 the measured Create Account fills matched fresh official sign-up frames exactly. No account was created. Primary geometry is **not** evidence that the whole form, font, IME or custom server menu matches.

### Picker

- Same 16:9, 16:10, 4:3, 21:9, 32:9 and compact viewports as above, plus the 1024×576 baseline; two synthetic profiles, settled idle state. Across seven viewports **56/56 circle geometry edges within 2 px** (worst 1 px). Six text anchors per viewport: **146/168 edges within 2 px** (worst 5 px). The Manage pill has **15/28 edges within 2 px** (worst 4 px). Font and wordmark still differ.
- At **700×576 with five profiles**, the old native layout painted four cards in row one, centered the fifth, and five real wheel events did not reveal Manage. Original and corrected native centers are x265/x435, rows y261/y439. The fifth stays left and scrolls into view at (265,362). At the bottom the original Manage pill spans x264–436; native x260–438, both at y505–543. Clicking native Manage actually enters edit mode. Empty-list recovery is deliberately preserved rather than hiding Add Profile behind Manage; a direct click in the empty 1280×720 and 700×576 fixture invoked the Add callback without entering edit mode.
- At **768×576 with six profiles**, pointer and horizontal wheel tests reached the first and sixth profile, with the corresponding selection callbacks in the synthetic adapter. These tests are not account mutations. The separately included `real_desktop_responsive_profile_picker_reachability` fixture uses real app types and synthetic route data; its assertions passed against an isolated real-renderer host. It still needs to run as part of the production crate. The two-profile typography/geometry results do not prove custom avatar URL, catalog artwork, PIN prompt or profile editing parity.

### Startup wait

The unchanged production startup renderer and current brand helper were checked at the same seven picker viewports, against fresh original release frames. The dark background matched (#0d0d0d); the centered native mark's bounding edges were consistently **+1, +2, –1, –2 px** versus original. Within the centered 180×90 logo crop, **18.26%** of pixels differed by >16 in any channel. The fallback consists of a square mark plus typed text; **it is not the official wordmark**. This compares the settled logo extent, not animation synchronization, the full launch sequence or a physical display.

## Account data is a separate open defect

Following the ordinary code path in this source revision, successful login pulls profile rows, but selected-profile startup opens local SQLite and Home reads its installed add-ons. The GPUI route does **not** pull the signed-in account's add-on rows before building those shelves. A fresh install can therefore show names in the picker but empty add-ons or Home. Builds without configured public-client endpoint and key take the intentionally local-only startup route instead of presenting sign-in. These are different cases. The native integration must use the existing account backend, maintain profile inheritance/PIN and ownership boundaries, preserve intentionally empty/disabled local lists, and never cloud-write or activate tracking as a side effect of viewing a profile. No account fix, production account request or credential is included in this visual milestone.

## Remaining visual coverage

The [domain-by-domain coverage ledger](native-coverage/README.md) covers Home and Continue Watching; Catalog/Search/Discover; Details/Episodes/Person/Streams; playback overlays; Library/Collections/Downloads; Settings; integrations and secondary surfaces. Historical paired comparisons there are state- and commit-specific. This pass did **not** re-run those screens across the full aspect matrix. Authentic signed-in/reopened app navigation, server chooser, real avatar artwork, transitions, other locales/keyboard focus, macOS/Windows/physical display and end-to-end account sync have not been accepted. Independent review of this **component milestone**, not the full app, checked the geometry and remaining gaps. No GitHub Actions ran and no final app score is issued.
