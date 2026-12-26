# Windows playback with Thin and Fat LTO

**Keep Thin LTO for Windows distribution.** Across 40 matched pairs, Fat
used 1.34% more app CPU time per second of playback. The approximate 95%
interval spans a 2.06% saving to a 4.87% increase. Fat used less CPU in
17 pairs. The [earlier eight-second H.264 test](windows-journeys.md) suggested
a 13.9% saving, which the longer tests did not reproduce.

## One-minute playback results

CPU columns give the mean app load as a percentage of one logical CPU,
including libmpv. The change column compares the two players within each
pair. Negative values favor Fat. Each row used its own Windows host, so
compare the two builds within a row. The subtitle row and plain H.264 row
cannot establish the cost of subtitles.

| Video at 24 fps | Thin CPU | Fat CPU | Paired change | Approx. 95% interval | Fat used less CPU |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1080p H.264 | 54.40% | 52.76% | −2.72% | −11.35% to +6.75% | 4/8 |
| 1080p H.264 with SRT | 60.39% | 59.99% | −0.35% | −9.88% to +10.19% | 5/8 |
| 1080p HEVC | 58.51% | 63.29% | +7.88% | −3.15% to +20.17% | 1/8 |
| 4K HEVC | 94.58% | 94.54% | −0.01% | −5.76% to +6.08% | 5/8 |
| 1080p AV1 | 62.77% | 64.26% | +2.23% | −5.20% to +10.25% | 2/8 |

- **Playback quality.** All 80 measured minutes had a live video surface,
  the expected codec and resolution, and 1,435–1,442 estimated frames of
  progress. Neither the decoder nor the video output reported drops during
  those minutes. Before timing began, video output had reported four drops
  total for Thin and five for Fat. In all 16 subtitle trials, the selected
  track had visible text at every one-second sample.
- **Memory.** The mean working set across trials was 224.20 MiB for Thin and
  223.51 MiB for Fat. Mean lifetime peaks through the measurement window
  were 255.36 and 254.72 MiB.
- **CPU cross-check.** Windows process cycles changed by −0.12% across
  pairs. Each scenario's estimate was within 0.5% of parity. CPU time varied
  considerably more. Neither metric measures battery drain or GPU power.

## How to read the measurements

The [playback run](https://github.com/haaihond/nuvio-gpui/actions/runs/51994035177)
used five parallel Windows Server 2022 jobs. Each ran both saved executables
sequentially on the same two-logical-CPU host with the same pinned libmpv.
After one discarded warm-up pair per job, each build went first four times
in eight pairs. Each launch used a fresh local profile and blocked outbound
app traffic. The first five seconds of playback were excluded.

Each video repeated a ten-second FFmpeg test pattern without audio. The
subtitle case used the same H.264 video stream with new SRT text every two
seconds. All jobs reported software decoding and gpu-next video output.
These results cover synthetic local playback on hosted VMs. Consumer
hardware decoding, physical display delivery, network streaming, audio and
battery life remain unmeasured.

**Timing check.** Three jobs reported a failure because four trials recorded
an extra sample. The timer woke less than 0.54 ms before the one-minute
boundary and waited another second. The saved per-second data allowed the
same first 60 intervals to be checked for every trial. Durations ranged from
59.9995 to 60.0119 seconds. All 80 passed the playback checks over those
intervals. Using all recorded intervals still gives +1.34% CPU. Removing
the four affected pairs gives +1.85%.

The [trial CSV](windows-playback.csv) lists every measured launch. Divide
CPU time by elapsed time for each launch, then take the Fat/Thin ratio
within each pair. The reported change is the geometric mean of those
ratios minus one. Intervals use a two-sided Student t interval on log ratios,
with one observation per pair. They are descriptive and assume independent
pairs. Trials share hosts and the overall estimate weights all five cases
equally. No real-world viewing mix was assumed.

## Saved benchmark builds

The [parallel build](https://github.com/haaihond/nuvio-gpui/actions/runs/51989422349)
used source at `a14e526` with opt-in counters,
local profiles, pinned Rust 1.100.1, x64 MSVC and the existing `dist` profile.
Only `CARGO_PROFILE_DIST_LTO` differed in the compiler settings. Thin built
in 27m 44s on an EPYC 9V74 and Fat in 36m 29s on an EPYC 7763. The different
hosts confound a direct build-time comparison. The executables measured
101.49 and 97.92 MiB respectively.

Both artifacts contain a benchmark executable and expire after seven days.
The playback scripts
stage the pinned libmpv DLL separately. All five jobs recorded identical
SHA-256 hashes for each executable and the DLL.

| File | SHA-256 |
| --- | --- |
| Thin | `e1077c26d8dbeed1365567bd9e20e0df9d4ae2150a5528ad61834a13da0c88de` |
| Fat | `3373dd080fca8dc79be562f487b5a6c2ddb10ea216fda614ff404a301abb320a` |
| libmpv-2.dll | `07c68bb211f23a218ded0a36eb12207dc3aeb44e5318ffca6ce9dcc7c3173906` |
