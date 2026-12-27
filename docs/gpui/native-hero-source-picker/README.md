# M15 Home Layout · Hero Catalogs: genuine reference

The checksum-pinned Linux x86_64 NuvioDesktop 0.1.44-beta .deb
(`f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c`,
source `e0625970a7e5770780c90afb5daf435492607394`) supplies the actual Compose
SettingsScreen, HomeScreen, HomeCatalogSettingsRepository and generated locale
strings. Fixture opens the real requested Homescreen Settings page directly
(Look → Layout → Home Layout in the shipped English application), keeps the
real sidebar, and uses real pointer scroll, disclosure clicks and switch
clicks. No features or images redrawn by the harness. Exact picker is an
**inline expansion** of the “HERO CATALOGS” group; not a separate popover,
no invented chips, modal surface or search.

Data equals the native fixture: one synthetic addon `fixture.hero`
(“Hero fixture”), three plain movie catalogs `first/second/third` named
“First catalog”, “Second catalog”, “Third catalog”, with no artwork.
Their fixture movies are `tt0000011`, `tt0000022`, `tt0000033` named
“First/Second/Third fixture movie”. Actual generated default labels use a
catalog type suffix (“First catalog - Movies”), not a bullet. Only the First
shelf is hidden; it remains a valid selected hero source. Any packaged
background capability call hits the harness's refusing local proxy.
No configured addon provider is contacted: synthetic sections go into the
packaged HomeRepository cache, then the real catalog-eligibility and
hidden-shelf projection is run. No production account or tracking state is
used. Release Home is mounted after successful storage readback, not in place
of a mocked picker; the phase transition is harness-controlled rather than
real sidebar navigation.

## Untouched captures and played interactions

Both 1100×860 / 1× wide and 1024×576 / 1× narrow:
1. **collapsed**: summary “2 of 2 selected”, First and Second selected.
2. **capped**: actual inline pointer expand then attempt to click the disabled
   Third row. First+Second remain selected; Third description visibly uses
   “Hero fixture • Limit reached (max 2)”.
3. **replaced**: actual First toggle off, Third toggle on; summary changes to
   Second+Third, and First shows the disabled-at-cap description.
4. **cleared**: actual second and third toggles off; “0 of 2 selected”,
   “No hero sources selected”, no hero preview eligibility; the two visible
   shelves remain intact.
5. **selected-home**: real switches reselect Second+Third; repository state
   is discarded, then reread via the packaged storage/sync. Home renders the
   actual cache-projected selected preview (“Third fixture movie” then
   “Second fixture movie” in this reproducible release sequence). No assertion
   that a different frontend must shuffle the first selected hero identically.

`release/*-readback.txt` records each selected array, packaged projected
hero list and visible shelves, then the local persisted payload after reloading.
These files originate directly from fixture runtime, with no handwritten
replacement. Raw PNGs are kept as emitted, 1× and untouched. The wide view is
the real desktop split category pane; narrow is the real single-page layout.
The snapshots intentionally scroll to the selector's lower content; whole-page
scroll/header/glyph differences are not evidence of equivalent state.
For diagnostics, exact expanded 52×32 nominal ON switch has white fill about
50×32. Rows are 81px apart at wide, 77px at narrow in the pinned app. Final
absolute probe rectangles are in `release/REFERENCE-MEASUREMENTS.json`, with
selector-card union and a tight switch ROI per row.

## Reproduce the two independently rendered applications

From `apps/desktop-gpui`, with the pinned release package and compiler JARs already present:

```sh
NUVIO_REFERENCE_CASES=hero-sources-wide,hero-sources-narrow \
  bash tools/reference-app/capture-linux.sh OUT RELEASE.deb COMPILER_CACHE
(cd OUT && sha256sum -c /path/to/this/release/SHA256SUMS)
NUVIO_VERIFY_RELEASE_FRAMES=1 bash tools/verify-desktop.sh
python3 -B tools/reference-app/check-hero-source-matrix.py \
  ../../docs/gpui/native-hero-source-picker/release FRESH_NATIVE_CAPTURE_DIRECTORY --require-all
```

All ten original raw PNGs and both generated repository readback logs reproduced their committed digests when the combined harness ran again offline. For native captures, the two viewports are genuine independent GPUI windows with matched synthetic catalog keys, per-viewport databases, pointer clicks and wheel scrolling. No native capture is a resized version of another viewport. The strict target remains a maximum 2 px per edge. The full regression runner now requires every one of the 94 declared anchors to remain inside this budget. The report lists any individual miss and preserves the actual scoped RGB differences; passing does not imply pixel identity or complete application parity. The independent selected-Home images and implementation-side feed assertions establish real selected source behavior, not identical hero shuffle order or whole-Home visual parity.

See [M15 integration evidence](../../archive/native-m15-integration/README.md).
