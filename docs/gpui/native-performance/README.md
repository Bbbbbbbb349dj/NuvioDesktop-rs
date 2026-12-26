# Local native navigation profile

[Home with a large account](large-accounts.md): what made it slow, what keeps it fast, and the build profile for others.

[Windows Thin and Fat LTO comparison](windows-lto.md) covers clean builds, app startup, memory and resize CPU.

[Windows LTO application benchmarks](windows-journeys.md) cover populated Home, scrolling, search, navigation, artwork and playback.

[Windows playback benchmarks](windows-playback.md) compare one-minute H.264, HEVC, AV1 and subtitle trials.

At 1024×576, Linux x86_64, debug, GPUI's software Vulkan offscreen renderer. This is a measurement of one run, not a threshold. The test seeds an isolated real SQLite catalog with one loopback addon and loads the genuine artwork bytes. The clock starts **after** platform/font preparation and fixture seeding, **before** creating the app window. Disk caches are not cold, and other local builds were running.

| Observation | Measurement |
|---|---:|
| Native window creation | 888 ms |
| First catalog data | 1612 ms |
| First decoded artwork | 3062 ms |
| Median Home → Details → Library → Home time (10 iterations) | 82.9 ms |
| Process RSS after first/last cycle | 251.95 / 252.00 MiB |
| Raw process CPU ticks over the 4.00 s observation | 418 (100 ticks/s) |

[Raw observations](navigation-linux-debug.json). Reproduce with `bash apps/desktop-gpui/tools/profile-app.sh` using the dependencies for `tools/verify-desktop.sh`. No personal configuration is read. An offscreen frame is not a displayed frame. This sample does not establish a leak, production startup time, desktop event latency, hardware GPU utilization or compositor frame pacing. [Full-resolution playback measurements](../performance/README.md) are separate.

**M7 repeat (debug, local software Vulkan, in parallel with other checks):** 1.07s to create the native test window, 1.79s to catalog data, 3.66s to the first decoded artwork. Ten real Home/Details/Library round trips had a median 81.5ms; sampled process RSS was 166.19 MiB on the first and 152.74 MiB on the last round. [Raw measurements](navigation-m7-linux-debug.json). This is neither physical display timing nor a leak proof.
