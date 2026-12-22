# Settings → Playback, M11

Compared untouched 1100×860 installed 0.1.44-beta and native captures using `compare-settings-playback.py`. The current native frame is `native/settings-playback-root-native.png`; The first native measurements are retained in the table for provenance; the final frame is the bundled Playback native image. The candidate fixture passed and preserves all nine real routes; this is Linux offscreen, not physical Windows/macOS playback testing.

| Item | First native vs release | Final native vs release |
|---|---:|---:|
| Scoped pixels with maximum channel difference above 16 | 12.18% | 4.26% |
| Active Media pill and icon backplate | Exact | Exact |
| Playback card surface bounds | [-1,-7,+1,-5] px | Exact |
| Row title x and y | About −4 px left and −6 px up | Starts 0–1 px right and 1 px up; one title's right edge differs by 3 px |
| Description starting position | About 4–6 px left and 2 px up | 0–2 px right and 1 px up |
| Back icon bright ink bounds | [-11,-1,-6,-8] px | Same (shared Back control not changed) |
| Playback heading | [0,0,+2,-2] px | Same |

Stream Selection and Up Next use the exact installed release text semantics; their rendered right edges are still 24 px and 25 px shorter, respectively, in the comparator's threshold region. The remaining descriptions deliberately name implemented native settings rather than implying unavailable capability: Player does not set a default engine for catalog sources; Skip Segments does not have separate recap/credits controls; Player Interface does not offer touch gestures; Audio does not select an output device; Subtitles does not yet have the full style settings; Video does not select HDR/video output; P2P does not select torrent profiles or cache. These are copy and coverage deviations, not new settings implemented by the visual pass. Comparable exact visual parity is not claimed for these text widths or the shared Back glyph.
