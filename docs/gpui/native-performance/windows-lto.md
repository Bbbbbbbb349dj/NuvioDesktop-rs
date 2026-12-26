# Windows dist build comparison

**Keep Thin LTO.** In this [Windows run](https://github.com/haaihond/nuvio-gpui/actions/runs/51964459874),
Fat LTO made the executable 1.65 MiB smaller but took four extra minutes to build.
The app used more CPU during window resizing in six of eight paired trials.
The small difference in app memory and inconsistent startup times give little
reason to change the distribution profile.

## Clean builds

Both builds used the desktop and shared source at `80f02bb` with Rust 1.100.1
on one Windows Server 2022 x64 runner (AMD EPYC 9V74, two logical CPUs, 8 GiB).
The benchmark commit
changed only the workflow and measurement scripts relative to `71b7e64`.
Both used the existing public account configuration and `dist` profile, with
four code generation units for the app. The only compiler setting changed was
`CARGO_PROFILE_DIST_LTO`, first `thin` and then `fat`. Each had an empty target
directory and pre-fetched dependencies. There was one build per mode, so
machine load, order and filesystem cache effects remain possible.

| Measure | Thin LTO | Fat LTO | Change |
| --- | ---: | ---: | ---: |
| Cargo build time | 28m 12s | 32m 12s | +14.2% |
| Build CPU time across processes | 3,171 s | 2,748 s | −13.3% |
| Peak summed build working sets | 4.19 GiB | 5.48 GiB | +30.7% |
| Peak build commit charge | 5.28 GiB | 7.46 GiB | +41.3% |
| Executable size | 101.65 MiB | 100.00 MiB | −1.6% |

Cargo times exclude packaging, downloads and installer tests. The account build
wrapper took 1,693.825 s and 1,934.358 s respectively. Windows job accounting
includes the wrapper and its children. The build used fewer CPU seconds with
Fat LTO but averaged 1.42 busy cores versus 1.87 with Thin LTO, so elapsed
time increased. Working sets were sampled every 250 ms and may count shared
pages more than once. Commit charge includes memory that may be paged out.

## App measurements

The runner blocked outbound traffic for each executable and launched it with
a fresh app data directory. One warm-up pair was discarded. Launch order
alternated for the eight measured pairs. The table shows medians by build.

| Measure | Thin LTO | Fat LTO | Change |
| --- | ---: | ---: | ---: |
| Time to first visible window | 306 ms | 255 ms | −16.8% |
| CPU to first visible window | 188 ms | 188 ms | 0% |
| Idle working set | 56.26 MiB | 55.54 MiB | −1.3% |
| Idle private bytes | 42.03 MiB | 42.69 MiB | +1.6% |
| Peak working set through resizing | 72.50 MiB | 71.43 MiB | −1.5% |
| CPU for 180 window resize requests | 820 ms | 914 ms | +11.4% |
| CPU from launch through resizing | 1,055 ms | 1,141 ms | +8.1% |

Both builds recorded a median of zero CPU time during five seconds at idle
at Windows timer resolution. The resize sequence targeted 25 requests per
second and included 500 ms to settle. It took about 7.7 s for both builds.
The observed client width varied by 84 pixels in every trial. Median CPU use
during this interval was 10.64% of one core for Thin and 11.87% for Fat.

The first visible window appeared sooner with Fat LTO in five pairs. Timing
varied widely and the probe did not measure when the app was ready for input.
These results cover the initial window. They cannot establish performance
while scrolling Home, searching, navigating a populated account or decoding video.
The separate generated video test detected no red/blue transitions for either
build, so all playback samples were excluded even though the workflow succeeded.

## Paired observations

Each cell lists Thin first and Fat second. CPU and window time are in milliseconds.

| Pair | First build | First visible window | Resize CPU | Session CPU through resizing | Peak working set (MiB) |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | Thin | 253.72 / 253.63 | 843.75 / 937.50 | 1062.50 / 1171.88 | 74.18 / 73.92 |
| 2 | Fat | 425.72 / 252.93 | 843.75 / 1000.00 | 1062.50 / 1203.12 | 72.47 / 69.45 |
| 3 | Thin | 259.74 / 402.61 | 843.75 / 1015.62 | 1093.75 / 1250.00 | 72.27 / 69.17 |
| 4 | Fat | 361.32 / 245.74 | 765.62 / 718.75 | 984.38 / 968.75 | 72.60 / 71.27 |
| 5 | Thin | 337.62 / 246.96 | 734.38 / 1093.75 | 968.75 / 1296.88 | 67.85 / 69.64 |
| 6 | Fat | 679.42 / 255.74 | 843.75 / 890.62 | 1093.75 / 1109.38 | 71.84 / 73.32 |
| 7 | Thin | 274.84 / 280.39 | 796.88 / 812.50 | 1000.00 / 1078.12 | 81.18 / 71.60 |
| 8 | Fat | 252.89 / 283.04 | 796.88 / 750.00 | 1046.88 / 968.75 | 72.52 / 72.84 |
