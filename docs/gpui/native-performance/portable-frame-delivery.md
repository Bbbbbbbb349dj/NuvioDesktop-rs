# Portable frame delivery under a stalled consumer

The installed cloud libmpv is Debian 0.40.0 (`libmpv.so.2.5.0`). Its
[public render header](https://github.com/mpv-player/mpv/blob/v0.40.0/include/mpv/render.h)
does not promise an opaque-alpha BGRA software target. Its documented
four-byte formats have an unspecified padding byte; the header explicitly
discourages relying on additional internal names. Using an internal format
because it happens to be accepted by one libmpv build would not make it
portable or establish correct alpha. The existing native-endian RGB target
and alpha/byte-order fixup are retained.

GPUI 0.3.0's `RenderImage` holds the `image::Frame` pixels and only publishes
borrowed bytes. There is no public reclaim/take-back API for a frame that the
renderer or image atlas may still own. This change does not pool backing
memory, mutate shared images, skip initialization, or change the software
decode/presentation format.

Instead it bounds *preparation* to one unread frame. If the application has
not yet taken the image, the render worker asks mpv to advance through its
documented `SKIP_RENDERING` flag. That call needs no target buffer and
does not run the expensive software paint. mpv retains a current frame
([render implementation](https://github.com/mpv-player/mpv/blob/v0.40.0/video/out/vo_libmpv.c));
the next read of the matching image ID wakes a retry only if work was
skipped. A paused resize is therefore retried even with no new playback
frame. Playback metadata stays on the watch channel and a stale image
read does not acknowledge a newer image. No code waits for the UI while
holding libmpv's render context.

The diagnostic `CPU surface unread-backpressure-skips` counts skipped render
requests. Each skip bypasses allocation, mpv software paint, opacity fixup and
GPUI image creation for that request. This is not a count of physical
presentations, dropped decoded frames, saved RSS or hardware acceleration.
The normal path still allocates and prepares every image it actually submits.

## Reproduce

From the GPUI workspace with local FFmpeg and libmpv, run the focused
`player::tests::real_uhd_unread_frame_backpressure` ignored test directly,
or run `tools/test-playback.sh`. The test generates a local colored 4K clip,
runs the previous eager policy as a test-only oracle and the bounded policy
twice, stops reading images while observing an advancing playback clock,
then checks paused resized pixels, alpha, and weak-owner teardown.
The unit test additionally verifies that only the matching acknowledgement
wakes skipped work.

### Frozen M8 result

The isolated real libmpv A/B passed in **8.49 s** in the unoptimized Linux test
build. At 3840 × 2160, during the deliberately unread interval, eager preparation
produced **13 new CPU images** in 1.428 s. Bounded delivery produced **zero** in
the equivalent stalls in both repeats (1.503 s and 1.460 s), skipping 18 render
requests in each while the playback clock reached 1.583 s independently.
All three sessions recovered a paused 640 × 360 frame with the expected red
and blue channels and opaque alpha, closed the renderer, and released the last
image's weak owner. CPU surface preparation across each complete session was
1,501 ms eager versus 205 and 186 ms bounded on this deliberately stalled
fixture. These measurements do not establish normal-load FPS, physical
compositing, hardware decode, HDR, or end-to-end A/V sync.
