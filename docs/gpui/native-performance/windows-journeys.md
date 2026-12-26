# Windows Thin and Fat LTO on populated Home and playback

**Keep Thin LTO for distribution.** Fat LTO used less CPU in six of eight paired
UI trials, but the complete sequence took about the same time. Loading Home
was quicker. Searches and navigation were slightly slower. Peak app memory
differed by less than 3 MiB. The [earlier resize test](windows-lto.md) found
higher CPU use with Fat LTO, so its result does not generalize to all UI tasks.

[Run 51980821029](https://github.com/haaihond/nuvio-gpui/actions/runs/51980821029)
used temporary instrumentation
based on `d62d049`. The [paired measurements](windows-journeys.csv) exclude a
warm-up pair. The two builds took turns going first. Each trial used fresh
local app data and synthetic loopback services. The same Windows Server 2022
runner, pinned Rust 1.100.1, x64 MSVC target and `dist` profile served both
builds. Only `CARGO_PROFILE_DIST_LTO` changed between them.

## What the app did

Times in milliseconds are medians across eight trials per build. CPU time is
for the app process, including its loaded libraries. The separate add-on
server is outside that process. The UI total sums the five timed phases for
each trial before taking the median. It excludes setup and settling pauses.

| Workload | Thin elapsed | Fat elapsed | Thin CPU | Fat CPU |
| --- | ---: | ---: | ---: | ---: |
| Load 36 catalogs with 1,440 titles | 175 | 141 | 250 | 195 |
| Scroll Home down and back, first pass | 10,471 | 10,401 | 758 | 711 |
| Scroll Home down and back, repeat pass | 10,200 | 10,166 | 148 | 102 |
| Six queries across six add-ons | 470 | 479 | 203 | 258 |
| Eight navigation cycles | 2,793 | 2,862 | 625 | 602 |
| **Timed UI total** | **24,041** | **24,164** | **2,000** | **1,875** |
| Decode and resize 96 PNGs | 492 | 488 | 492 | 484 |
| Play a local 1080p H.264 clip for about eight seconds | 8,016 | 8,020 | 3,258 | 2,805 |

- **Catalogs and scrolling.** Timing began after installing the add-ons.
  The test waited for Home to finish loading all 36 rows, then waited for
  artwork before scrolling. Each pass moved the actual scroll handle through
  240 positions, traversed 12,685 logical pixels and returned to the top.
  Each registered at least 240 render calls and ended with 360 decoded images.
  Poster URLs were distinct and used 24 generated designs. These times include
  frame scheduling and test polling. Render calls cannot establish displayed FPS.
- **Search.** Each query issued 36 catalog requests and returned 1,440 entries.
  The server returned the same synthetic entries for all six query strings.
  Timing includes result handling and drawing, with no typing delay.
- **Navigation.** Each cycle visited Home, a different title's details, Home,
  Library, Calendar, Library and Home. The test checked each destination.
- **Images.** A separate process repeatedly decoded the same generated
  640×960 PNG with the app's artwork decoder, checked the 160×240 RGBA byte
  count and discarded the output. This isolates the work from network and disk I/O.
- **Playback.** A separate process played a locally generated 24 fps clip using
  the pinned libmpv. All 16 trials had an active video surface, correct decoded
  dimensions and advancing playback. Estimated frame numbers advanced by 187–192.
  The decoder and video output reported zero drops throughout the samples.
  Fat LTO used less CPU in five of eight pairs, with wide variation. The median
  CPU difference of −13.9% is inconclusive. The test cannot certify physical
  display delivery or performance on a consumer GPU.

The median peak UI working set was 327.84 MiB with Thin and 325.19 MiB with
Fat. The corresponding playback peaks were 156.53 and 155.68 MiB. Each peak
is the process high-water mark when sampled. Windows reported CPU time in
15.625 ms increments. One Thin repeat scroll registered zero CPU time despite
240 render calls. We kept the trial and treat small CPU differences cautiously.

## Why these builds finished sooner

Cargo reported 19m 17s for Thin and 21m 23s for Fat, with clean target
directories and incremental compilation disabled. Fat added 2m 06s (10.9%).
The earlier account-enabled builds took 28m 12s and 32m 12s respectively.

GitHub assigned an AMD EPYC 9V45 this time and a 9V74 previously. Both
runners exposed two logical CPUs and about 8 GiB of RAM. Both runs logged
496 compilation entries per build. In the Thin builds the interval from the
first crate to starting GPUI fell from 7m 02s to 4m 46s, before compiling
the app. Host performance or contention likely contributed. The runs also
differ in account configuration and measurement code, so these numbers
cannot isolate the cause or predict future installer build times.
