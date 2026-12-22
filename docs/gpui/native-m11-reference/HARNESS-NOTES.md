# M11 genuine release fixtures and reproducibility

The Git checkout contains the released captures and [hash manifest](SHA256SUMS),
matching final native frames in [native/](native/), and earlier, unmodified
Search/Startup native frames and JSON in [pre-tune/](pre-tune/). Reference:
official Nuvio Desktop Linux 0.1.44-beta package (SHA-256
`f9ae4c005643722cb7a7e78a8bfcb00f1b30f46d0f74b8c6ac05df389d2e524c`), source
commit `e0625970a7e5770780c90afb5daf435492607394`. The harness compiles driver
code, not replacement layouts: the packaged Compose classes render the states.
Provider data is synthetic and loopback-only; no production login or requests.

## Reproduce from the repository root

Compare the existing captures without rebuilding or supply new, matching
native files from a fresh isolated fixture run:

```bash
ref=apps/desktop-gpui/tools/reference-app
evidence=docs/gpui/native-m11-reference
(cd "$evidence" && sha256sum -c SHA256SUMS)
python3 "$ref/compare-search-no-results.py" "$evidence/search-no-results.png" "$evidence/native/search-no-results-native.png"
python3 "$ref/compare-startup.py" "$evidence" "$evidence/native"
python3 "$ref/compare-settings-playback.py" "$evidence/settings-playback.png" "$evidence/native/settings-playback-root-native.png"
```

With a verified local release package and the Kotlin dependency cache supplied
as `RELEASE_DEB` and `KOTLIN_CACHE`, regenerate the originals separately:

```bash
NUVIO_REFERENCE_CASES=search-no-results,startup-wait,startup-wait-narrow,settings-playback \
  bash "$ref/capture-linux.sh" release-m11 "$RELEASE_DEB" "$KOTLIN_CACHE"
python3 "$ref/verify-m11-release.py" release-m11 --expect-hashes "$evidence/SHA256SUMS"
```

The six release images from a combined regeneration matched the independently
rendered originals byte-for-byte. The validator rejects missing files and
checks dimensions, visible ink and both intermediate startup phases. To
recreate the native layout regression locally, see the
[automated gate and fixture requirements](coverage.md#automated-layout-regression-gate).

| Released capture | Fresh native findings |
|---|---|
| `search-no-results.png`: 1024×576, hand-typed `nothing`, settled no matches from a synthetic public catalog | Paired unfocused frame: field/card/heading/support geometry exact, scoped RGB >16 at 3.143%; see [JSON](search-no-results-m11.json). |
| `startup-wait-128ms.png`, `startup-wait-832ms.png`, `startup-wait.png`: 1024×576 post-intro loader at 128/832/1616 ms; narrow at 720×576 and 1616 ms | Wordmark bounds exact in all four, arcs within 1–2 px. Scoped RGB >16 is 0.129–0.266%; see [JSON](startup-m11.json). The native reduced-motion image is behavioral evidence, not a fifth paired release state. First-install intro was not matched. |
| `settings-playback.png`: 1100×860; actual released Media category and Playback row clicked | Native real Settings route with all nine rows. Pill, icon backplate and card exact; scoped RGB >16 at 4.261%. Shared Back glyph and text-width deviations keep the strict all-anchor result false. See [measurements](PLAYBACK-MEASUREMENT.md) and [JSON](settings-playback-m11.json). |

The first focused native run passed 7/8; only Account failed before a remote
call because it tried to click an unpainted row in the default Look category.
The 4/4 focused retry used the real You → Account path and passed guest/local
non-eligibility, Cancel/mismatch no-network checks, and matching registered
synthetic-account pull into only the selected SQLite profile. That functional
result is not a visual Account pair or a live-account verification. None of
the figures is a whole-app or whole-screen parity grade.
