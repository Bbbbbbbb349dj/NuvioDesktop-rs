# Alternate desktop top bar: release and native

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

The Linux harness renders the unmodified packaged 0.1.44-beta
`DesktopNavigationBar`, `JellyNavigationBar` and `ProfileSwitcherTab`; the
tablet pill widget is not substituted. The scene uses the same default dark
theme at 1×. It contains only the navigation widget over the release background.
The 720 px reference selects Search using a real Compose pointer click; the
hovered 1024 px reference moves the Compose pointer over the idle Home strip.

| Layout | Release raw | Native raw | Comparison | Farthest edge | RGB delta >16 |
|---|---|---|---|---:|---:|
| 1024×576 Home, adaptive idle | PNG (`release-topbar-adaptive.png`) | PNG (`native-topbar-adaptive.png`) | [JSON](compare-topbar-adaptive.json) | 1 px | 0.33% |
| 1024×576 Home, adaptive hover | PNG (`release-topbar-adaptive-hover.png`) | PNG (`native-topbar-adaptive-hover.png`) | [JSON](compare-topbar-adaptive-hover.json) | 2 px | 2.71% |
| 720×576 Search, forced Expanded | PNG (`release-topbar-expanded.png`) | PNG (`native-topbar-expanded.png`) | [JSON](compare-topbar-expanded.json) | 2 px | 3.17% |

Only y=7–62 of the complete raw frames is scored. The reference blank body is
intentionally different from the native app body. Idle compact Home and narrow
Expanded Search have exact selected-pill bounds. The adaptive hover outer
track matches the original bounds. All 15 named anchors pass the 2 px budget.
This is measured settled styling, not a claim
of released Jelly spring/drag deformation, Gaussian backdrop blur, whole-screen
visual parity, or a tested third (>1600 px) breakpoint.

`real_desktop_topbar_breakpoints_and_scoped_navigation` exercised native
pointer hover/leave, actual arrow selection and Enter activation using the
shared `nav:*` registry, Settings pointer activation, Appearance and Escape
Back, and persisted Expanded style on a second real 720 px native window.
A disposable authenticated guest used the avatar's alternate action to open
the existing protected profile gate with the previous data no longer mounted.
The main Settings activation remains normal pointer click. The native
alternate actions are right-click, hold and release, or Shift+Enter; they open
the full protected picker rather than reproducing the release's floating
drag-to-select profile popup. The existing sidebar stays in its own unchanged
layout.

```bash
ref=apps/desktop-gpui/tools/reference-app
NUVIO_REFERENCE_CASES=topbar-adaptive,topbar-adaptive-hover,topbar-expanded \
  bash "$ref/capture-linux.sh" /tmp/nuvio-topbar-reference
python3 "$ref/compare-topbar.py" topbar-adaptive RELEASE.png NATIVE.png
```

The packaged release and original file checksums are recorded by the shared
reference harness. The raw native counterpart is generated from the real
native fixture via `apps/desktop-gpui/tools/verify-desktop.sh`.
