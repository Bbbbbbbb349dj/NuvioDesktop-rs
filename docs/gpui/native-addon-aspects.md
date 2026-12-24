# Installed Addons: wide inline and compact standalone screens

This is a **UI-only** milestone for the Addons manager opened from Settings, not the signed-in account-data fix. The comparison used the actual packaged Nuvio Desktop **0.1.44-beta** and native GPUI components at the same viewport, dark theme and scale 1. The source baseline for these changes was `4a77d8ce`. No original/private frames, fonts, binary dependencies or account data are checked in.

## What was different

Previously GPUI used a sidebar with the same full-width inner Addons component even when the real release chose a split Settings manager or a standalone screen. At 1280×720 the native cards began at **x84**; the original began at **x388**, after the main sidebar, the 280 px Settings drawer and its 40 px detail inset. At 700×576 the reverse happened: the native rail still consumed 68 px; the standalone release began at **x16**. Native empty state was a line instead of an explanatory card, and installed native cards omitted most of the displayed manifest metadata (160 px vs ~285 px for the matched two-row fixture).

The native Addons route now uses the existing Settings category drawer when the available width after the selected rail is at least 960 px. Below that, it uses a standalone fixed header and scrollable content with an actionable Back and fullscreen control. Returning via Back restores Media Settings without relying on an empty history stack. The inner screen now shows the release-style empty-state panel, manifest description, status/resource/catalog/config badges and resource summary from already-loaded metadata. This code does not upload, download, trust, install or enable any provider. Original native install/refresh/reorder/configure/removal callbacks and their existing ownership/consent checks remain in place. The eleven newly used copy keys have English and Dutch entries in the existing resources; this run measured English only.

## Measurements and interaction

The [optional offline capture tool](../../apps/desktop-gpui/tools/reference-account-aspects/README.md) runs unchanged public release classes. The wide Settings shell was rendered using its real `MainTabsDestination`; the narrow manager uses the actual standalone `AddonsSettingsScreen` reached from Content & Discovery, **not** a simulated wide Settings shell. All 49 Addons reference frames reproduced byte-for-byte, and all 53 earlier account frames remained reproducible. These are isolated release components rather than an installed release session. The paired native shell similarly used actual GPUI components, production font policy (installed Inter), and a synthetic route/data host. No Actions underlie these results.

| Window | Native layout | Three empty surfaces | Full frame pixels differing >16 RGB |
| --- | --- | --- | ---: |
| 1280×720 (16:9) | Settings split | exact | 1.678% |
| 1280×800 (16:10) | Settings split | exact | 1.510% |
| 1024×768 (4:3) | standalone | exact | 1.450% |
| 1680×720 (21:9) | Settings split | exact | 1.269% |
| 2560×720 (32:9) | Settings split | exact | 0.831% |
| 700×576 (compact) | standalone | exact | 2.764% |
| 1024×576 | standalone | exact | 1.933% |

- **Full shell, empty state:** Overview, Add and Empty panel bounds were identical for all 21 rectangles (84 edges). The title’s four ink edges were within 2 px at all seven sizes. Exact example: at 1280×720 the three panels span x388–1239 and y193–292 / 332–493 / 533–618. At 700×576 they span x16–683 and y101–200 / 240–401 / 441–550. These are inclusive solid-fill bounds, not a whole-screen parity verdict.
- **Inner content:** Across seven matching detail-area crops, 140/140 empty surface/field/button edges matched exactly. For 12 fully visible installed cards across the same crops, 48/48 edges were within 2 px. The native installed-card height is 284 px versus the release's 285 px in this synthetic state; gaps are 18 px on wide and 12 px on standalone. Disabled Install fill matches #6d6d6d. For 13 empty-state text anchors per viewport, 322/364 edges were within 2 px; worst difference 10 px (Installed Addons section label).
- **Pointer/focus routing:** Eight Back clicks, including both sides of the layout boundary, returned to Media Settings. A real wheel event scrolled installed content at 700×576 without moving the native header; Back remained reachable. At 700×576 and 1280×720, three actual Escape inputs first dismissed the removal confirmation, then blurred the URL editor, then returned to Media Settings. The four shell component tests passed and ten recaptured RGB frames were unchanged. For two synthetic installed sources, all 63 pointer callback assertions across seven sizes passed; seven clicks on disabled Install were inert. Callbacks were observed in a non-mutating component adapter, not exercised against a real provider or account.
- **Reproduction:** Run the [release reference tool](../../apps/desktop-gpui/tools/reference-account-aspects/README.md) with `--surface addons`; then pass the same-state original and a scale-1 native full-window frame to `python3 apps/desktop-gpui/tools/reference-account-aspects/measure-addons-cards.py ORIGINAL.png NATIVE.png`. The latter reads both images offline and prints three connected-fill rectangles and signed edge deltas. It fails on different frame sizes or missing/misaligned surfaces; a displaced-by-4-px control was detected.

## Still open

At the bottom of the compact original, the pinned header compresses its top inset by about 10 px; native keeps a fixed inset. The release drag grip still differs from the native accessible up/down actions. Fonts/letter spacing, icon treatment, remote source artwork and the outer profile avatar can differ. The authenticated add-on metadata experiment based on the previous main, if it runs, is **not** verification of this newer UI. Installed-app entry/navigation, physical fullscreen, OS input and full original parity still need proof. No app release or final acceptance score is implied.
