# Person: an actual original-vs-native comparison

The native Person screen now uses a responsive sidebar/compact header, biography and profile facts, and distinct Popular/Latest/Upcoming credit rails. Credits are deduplicated and sorted once for the current result. The photo and metadata come from the existing profile-scoped backend; credit actions use the typed movie/series and exact ID, not text or a new provider lookup. Native tests exercised real wheel, click, focus/Enter, Back, biography expansion and a 501-credit list through bounded rendering.

## How the pair was made

Two **fresh** independent runs of the unmodified public [0.1.44-beta Linux release](https://github.com/NuvioMedia/NuvioDesktop/releases/tag/0.1.44-beta) produced identical original hashes. The [small independent original fixture](../../apps/desktop-gpui/tools/reference-app/person/PersonReference.kt) places one fictional performer and three offline credit records in its in-memory TMDB cache, confirms the exact object is selected, and calls the released `PersonDetailScreen` with its real theme, typography and normal lifecycle. The loader, public package, JVM shim and compiler cache are checked. Actual socket creation is refused before execution. No external photos, account, API credential, font transfer, screenshot export or substitute drawing was used.

Two matching synthetic **native component** captures used the real new GPUI renderer, no art, no hover, identical rows, scale 1, same viewports and an installed fallback font (Inter). They are not captures of the full current executable or a physical display. Compare at the top of the screen with Back visible and no navigation shell. Unchanged original frames at 63/79 and both independent runs were byte-identical:
* 1060×760: `d5a9c1f44a51954884476400c5965b742eb47b7ba3d4373c16ede52b3c60db70`
* 760×760: `42c82521d5814c35a7504136e50811ad7eb08acd1e91baf84d04ad6fd876f547`

| Measurement | 1060×760 | 760×760 |
| --- | ---: | ---: |
| Avatar/poster solid-interior x/y/width/height within 2 px, before | 4/24 | 5/16 |
| Same measures, corrected | **24/24** | **16/16** |
| Fraction of viewport pixels with any channel difference >16, before → after | 5.5216% → 3.1266% | 4.2251% → 2.7287% |
| Separately measured label bounds within 2 px (OCR; all named labels recognized) | **18/32** | **15/28** |

The initial comparison exposed a real error: native rendered 120-pixel, gray-34 cards instead of the release's 176-pixel, gray-26 placeholders with centered titles and separate captions. In the reference, the 126 dp catalog width is scaled by 1.4 and rounded. The wide original starts its first Popular poster at (433,84), the compact original at (20,411); corrected native uses (433,84) and (20,412). The [before](../../apps/desktop-gpui/tools/reference-app/person/before.json), [after](../../apps/desktop-gpui/tools/reference-app/person/after-art.json) and [label](../../apps/desktop-gpui/tools/reference-app/person/after-labels.json) files contain exact per-anchor observations and frame hashes. Boxes are measured from raster interiors, **not inferred widget rectangles**. For audit, neither image is scaled or registered before comparison. The label gate is red. Do not treat 40/40 art geometry as full visual parity.

## Reproduce the original and measure new native frames

From a normal source checkout on Linux x86-64, provide the exact official DEB, six preverified compiler JARs as listed in the script, and an empty private output directory. With libseccomp, a C compiler and standard Linux tools installed:

```sh
P=apps/desktop-gpui/tools/reference-app/person
python3 "$P/deny_sockets.py" /bin/bash "$P/capture_person.sh" "$OUT" "$OFFICIAL_DEB" "$COMPILER_CACHE" "$P/../java.c"
python3 "$P/compare_person.py" --reference-wide "$OUT/person-1060-79.png" --native-wide "$NATIVE_WIDE" --reference-compact "$OUT/person-760-79.png" --native-compact "$NATIVE_COMPACT"
python3 "$P/compare_labels.py" --reference-wide "$OUT/person-1060-79.png" --native-wide "$NATIVE_WIDE" --reference-compact "$OUT/person-760-79.png" --native-compact "$NATIVE_COMPACT"
```

The two comparator programs require Python/Pillow/NumPy/SciPy; the second also uses Tesseract. A nonzero label result is expected at this checkpoint. The local native renderer's eight tests passed strict Clippy and formatting. The complete app was not built here. Gradients, typography, scrollbars, transition/hover behavior, badges, the real integrated backend route and all three platforms still need work or verification. The original hardcodes April 3, 2026 for calculating a living person's age; the native display intentionally uses the actual date rather than reproducing an inaccurate age.
