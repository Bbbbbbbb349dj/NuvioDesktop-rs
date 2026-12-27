# Settings category navigation

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

This evidence is separate from the already-verified default
Look capture. The packaged Linux 0.1.44-beta Settings Watch root (`release-settings-watch.png`)
shows the result of a real pointer activation on Watch, with the pointer moved
away before capture. The same [released Settings screen](https://github.com/NuvioMedia/NuvioDesktop/blob/0.1.44-beta/composeApp/src/commonMain/kotlin/com/nuvio/app/features/settings/SettingsScreen.kt)
also supplies the narrow root at 1024×576, where the 68 px application rail leaves
956 px and the category sidebar is not mounted. The narrow reference (`release-settings-narrow-no-switch.png`) omits
profile switching, as does a local native profile, but its packaged default
server still displays Watch Party. Do not compare group heights or full narrow
pixels as equivalent; use it for the shell breakpoint and Search/header.

At 1100×860 and scale 1, the release category divider is at y=180. The selected
Watch indicator has bounds [80,313,336,369] (right and bottom exclusive);
the prior native sidebar's divider and rows were 6 px too high. The release
selected row and icon use the white theme's perceptual blends #2a2a2a and
#484848 rather than the prior fixed native #252525 and #444444. The native
implementation keeps established root control routes and uses the active theme's
accent for the two selection tints. Stable native focus handles support arrow
navigation within the category list without selecting until activation, and
Right hands focus to the content/search. Narrow remains a single list in the
same You, Look, Watch, Services, System order.

The exact frozen M9 Linux offscreen executable passed
`real_desktop_settings_category_navigation` (3.70 s) and
`real_desktop_settings_persist_native_actions` (6.18 s). The first used real
input to test arrow boundary and activation, Right into the Settings search,
pointer selection, playback round-trip back to the active category, and narrow
single-column navigation. The second explicitly moves the pointer out of the
application rail for the compact capture, avoiding an incomparable hovered
navigation overlay. Neither uses production account data or proves physical
controller or native display-server behavior.

## Matched captures and measurements

- Wide native Watch (`native-settings-watch.png`), [wide raw machine report](compare-settings-watch.json).
  The divider `[70,180,347,181]`, active Watch pill `[80,313,336,369]`
  and icon backplate `[96,325,128,357]` matched exactly. The group Surface fill
  was release `[389,238,1059,385]`, native `[388,237,1060,386]` (each edge
  differs by 1 px). Watch title ink extends 5 px farther right in GPUI,
  with a left edge 2 px earlier and top 1 px lower. In the scoped comparison,
  3.04% of pixels differ by more than 16 levels in a channel.
- Narrow native root, collapsed rail (`native-settings-narrow-collapsed.png`),
  [narrow raw machine report](compare-settings-narrow.json).
  Search fill edges each differ by 1 px. Settings title shares its left edge;
  the native ink starts 2 px lower and extends 5 px farther right. The
  header/Search region has a 2.59% difference above 16 levels. Account groups
  are intentionally excluded due to the Watch Party capability mismatch.
  The fullscreen affordance and scrollbar also differ visually; their exact
  polish is outside this category navigation check.

These are raw, unmodified screenshots with half-open bounds and bound SHA-256
values. The results verify the named navigation anchors and controls, not
pixel-identical rendering or parity across Settings subpages.
