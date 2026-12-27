# Series Details: seasons and episode cards

> The original screenshots were omitted from the source import. Filenames below identify the frames used for measurement.

The Linux harness renders the unmodified packaged 0.1.44-beta
`DetailSeriesContent` inside the released theme. A deliberately out-of-order
series contains two main seasons and Specials with real rendered synthetic
artwork. The wide case has one 25% watched-progress entry. The narrow case
really clicks Season 2 inside Compose and includes one future episode and
one episode flagged unavailable. The release captures contain the official
component, not the entire Details page.

| State | Official raw | Native raw | Scoped comparison | Largest anchor edge | RGB delta >16 |
|---|---|---|---|---:|---:|
| 1024×576, Season 1, 25% progress | PNG (`release-series-season-one.png`) | PNG (`native-series-season-one.png`) | [JSON](compare-series-season-one.json) | 2 px | 2.00% |
| 720×576, Season 2, future and unavailable | PNG (`release-series-season-two.png`) | PNG (`native-series-season-two.png`) | [JSON](compare-series-season-two.json) | 2 px | 2.93% |

Both raw native frames were captured from the verified frozen M6 executable
with actual Details scrolled until the Seasons component begins at y=70.
This compares the same local alignment without moving or rewriting captured
pixels. Selected-season fills, the first two thumbnail top/width bounds and
both scrollbar thumbs match exactly. All 18 named anchors, including the
synopsis, date, progress fill and unavailable badge, are within 2 px.
The title menu, cast and lower Details content outside the tested section are
not part of this comparison.

Native smoke passed on both viewports: real vertical and horizontal wheel
input remain independent, a real Season 2 click resets the row offset, an
upcoming card stays inert, the focused released episode enters its real addon
Streams route, and Escape Back restores the same season and exact scroll
offset. The guarded image decoder unit also passed, verifying that a
high-contrast synthetic thumbnail is blurred when requested while the
original decode remains unmodified.

The native code selects the resume season, orders numbered episodes and
Specials, and only enables real released targets. It uses the active profile’s
stored watch data and Detail Page episode display choices. Spoiler-sensitive
artwork is decoded to a distinct blurred texture off the UI thread when
requested; it never temporarily displays a sharp thumbnail. The horizontal
rail renders the visible card window plus overscan and uses the existing
guarded artwork cache and real addon Streams path. The current comparison
covers the default horizontal cards, not the list mode, every season poster
combination, or release transition animations.

```bash
ref=apps/desktop-gpui/tools/reference-app
NUVIO_REFERENCE_CASES=series-season-one,series-season-two \
  bash "$ref/capture-linux.sh" /tmp/nuvio-series-reference
python3 "$ref/compare-series.py" series-season-one RELEASE.png NATIVE.png
```

The packaged release and source PNGs are verified by the shared harness.
Native inputs are driven by
`real_desktop_series_seasons_scroll_and_back` in the GPUI offscreen fixture.
No external playback provider, production account, or OS compositor is used.
