# Repeatable comparisons of fresh native windows

From the repository checkout, with Rust, the Linux fixture renderer, libmpv, FFmpeg and
Python/Pillow available:

```sh
NUVIO_VERIFY_RELEASE_FRAMES=1 apps/desktop-gpui/tools/verify-desktop.sh
```

This runs the app scenarios and feeds **the directory they just produced** to
`tools/reference-app/check-screen-matrix.py`. A separate virtual environment can
be chosen with `NUVIO_VISUAL_PYTHON`. The output is a machine-readable report
inside the isolated run directory. To recheck that same run:

```sh
python3 apps/desktop-gpui/tools/reference-app/check-screen-matrix.py /path/printed/by/verify-desktop
```

The six initial states use the original 0.1.44-beta Home shelf, Discover genre
popup, two seasons on Series Details, wide Watch Settings and narrow root Settings.
Each original PNG is identified by its SHA-256. The gate rejects a missing,
damaged or wrong-sized capture, absent anchor, edge outside its defined limit,
or excess color disagreement in the measured region. A failure remains a
failure: the script does not align, scale, recolor or rewrite either capture.
Home has three geometry anchors rather than a color budget. Other states use
their explicitly defined comparison regions. The only 5px tolerances are the
two documented Settings heading ink boxes; other edges allow 2px.

Thirty-five edge boxes across six states are **not a whole-screen or whole-app
parity result**. Text style, unmeasured areas, hover/transition paths, physical
compositors and other resolutions still require their own checks. Preserve raw
captures, original hashes, and the complete failing/passing report when updating
these tolerances. Never copy a checked-in native screenshot into the test directory.

## M10: fresh complete run

After repairing both identity regressions, 57 real native window scenarios passed together in 129.07 seconds using a disposable Linux
Vulkan software renderer, local databases, generated media and loopback fixtures. The
[raw run report](m10.json) comes from that same run, not the previously checked-in GPUI
captures. All 35 declared anchors passed. Maximum edge errors: Home 1 px, Discover 1 px,
Series (each season) 2 px, and the wide/narrow Settings heading ink boxes 5 px. Scoped RGB
fractions above the declared threshold were 3.190% Discover, 1.996% / 2.935% Series seasons,
3.042% wide Watch Settings and 2.591% narrow root Settings. Home has no color budget.
All of those thresholds describe the declared regions only.
