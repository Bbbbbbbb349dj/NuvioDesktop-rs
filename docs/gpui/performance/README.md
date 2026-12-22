# Portable playback measurements

Linux x86_64, optimized Rust test binary, software decoding as reported by libmpv, synthetic six-second moving MPEG-4 at 24 fps. Each row ran in a separate process, with sessions opened and closed sequentially. Compilation and clip generation were excluded. The process did not create a display, GPUI atlas or audio output device. These are measurements of the portable CPU image pipeline, not on-screen startup, GPU utilization, HDR, or sustained display FPS.

| Size | Sessions | First complete full-size image | Mean CPU cores | Process peak RSS | RSS after first → last close | Data |
|---|---:|---:|---:|---:|---:|---|
| 1920x1080 | 3 | 35–147 ms | 0.72 | 163.4 MiB | 107.5 → 147.1 MiB | [JSON](1080p.json) |
| 3840x2160 | 5 | 64–192 ms | 1.67 | 524.3 MiB | 210.3 → 445.0 MiB | [JSON](2160p.json) |

Every cycle reached EOF and the worker closed. Counts of prepared/observed frames are not unique video presents: exposure and final redraws can repeat a frame, and the latest-value channel can skip older ones. Each JSON includes the CPU preparation histogram and teardown latencies.

**Follow-up:** RSS rose across repeated closes even after dropping the final receiver-held frame. A separate development-build diagnostic with fewer glibc arenas retained less memory; that neither proves a leak nor rules one out. Investigate retained codec buffers and allocator arenas on a representative native run before considering this a production performance pass. Do not apply a process-wide allocator workaround based on this fixture. See the [reproduction command](../../../apps/desktop-gpui/README.md).

A follow-up Linux **debug** run added weak ownership checks for observed full-resolution CPU images. It observed 90 and 106 distinct 4K images across two sessions, and no strong image owner remained after either session and its output receiver were closed. Process RSS still rose from 239.5 MiB to 364.1 MiB. This rules out the observed CPU image owners as the source in this offscreen fixture, not libmpv, allocator retention or native sprite-atlas behavior. New profiling JSON records this as `observed_cpu_image_owners_after_close`; the optimized captures above predate that instrumentation.
