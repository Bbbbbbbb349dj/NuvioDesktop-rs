# M12 Linux playback lifetime controls

A direct software libmpv session reproduces most of the process-memory
growth measured in repeated GPUI playback, without constructing a GPUI
image, atlas, or window. Growth tapered in the 60-cycle replay but had
not stopped. This does not identify a leak or establish that longer or
different workloads stay bounded.

Both series used the same initial M12 Linux fixture, whose integrated
suite passed 68 tests, before later UI-only polish. Fixture SHA-256:
`a6762609fc934bf8965199d1de74727ab0cfda7b903ed87e845eff6dbdb97702`.
The generated 8.000 s, 480×270, 24 fps MPEG-4 clip SHA-256 is
`19169a978e7d75e1890052a3d714d1c63057e9c84f9b8b6be368cdc3125a9276`.
Debian libmpv 0.40.0-3+deb13u1 SHA-256:
`a6209320c6f0d216747ab661d487e3d359bc1ba172467b8685629512f27f12b9`.

Each arm ran in a fresh disposable process and config/cache/runtime roots,
with the clip named `clip.mp4`, `NUVIO_GPUI_HWDEC=no`, the same requested
1024×576 viewport and no malloc trim. Set `NUVIO_PROFILE_PLAYBACK_CYCLES`
to 12 or 60. Build the fixture with `offscreen-fixtures` and invoke the
same binary with each exact filter plus
`--exact --ignored --nocapture --test-threads=1`:

- `desktop::smoke::performance_playback::profile_direct_libmpv_lifetimes`
- `desktop::smoke::performance_playback::profile_native_playback_without_window`
- `desktop::smoke::performance_playback::profile_native_playback_lifecycles`

The 12-cycle series ran direct → no window → window; the 60-cycle series
reversed that order. All 216 opens advanced to at least 180 ms with a frame
and all closes met the 2 s resource-settle guard without retry. Both controls
returned to 4 threads / 10 file descriptors; the window returned to 53 / 21.
No sampled frame/buffer owners survived. One sampled weak reference does not
measure all heap allocations, and process RSS includes mapped files and
allocator caches.

| Cycles per arm | Mode | Process VmRSS KiB start → final | Anonymous KiB start → final |
|---:|---|---:|---:|
| 12 | Direct libmpv | 45,664 → 207,300 | 7,120 → 115,084 |
| 12 | No window | 46,028 → 203,440 | 7,120 → 107,316 |
| 12 | GPUI window | 209,220 → 403,904 | 54,212 → 175,848 |
| 60 | Direct libmpv | 45,004 → 217,356 | 7,124 → 126,288 |
| 60 | No window | 46,364 → 225,980 | 7,120 → 130,180 |
| 60 | GPUI window | 209,968 → 424,588 | 54,416 → 194,936 |

| Mode | Settled VmRSS KiB: cycle 12 / 24 / 36 / 48 / 60 | Change from cycle 36 to 60 |
|---|---|---:|
| Direct libmpv | 187,772 / 207,800 / 215,744 / 216,904 / 217,100 | +1,356 |
| No window | 203,416 / 214,444 / 224,168 / 224,308 / 225,980 | +1,812 |
| GPUI window | 410,316 / 420,660 / 422,228 / 422,336 / 424,684 | +2,456 |

Final process samples and last quiescent reads are separate. The direct
control uses shared libmpv prep, software output, bounded callback wake
queue and initialized raw CPU buffers, but no GPUI image/output watch or
unread-frame gate. Its client loop runs on the test thread. The no-window
control uses the native player pipeline and CPU RenderImage without GPUI
application, atlas, or window drawing. The window fixture uses GPUI's
headless Vulkan renderer with software graphics, not a physical GPU.
Different baselines, file PSS, notification and scheduling behavior make
component-level memory attribution unsupported. The slopes here are not
a confirmed steady state or a universal bound.

Full per-close and settled measurements, both controls and window:
[12 cycles](m12-playback-lifetimes-12.json) and
[60 cycles](m12-playback-lifetimes-60.json).

## Separate render-wake experiment (not a memory result)

An off-tree A/B at the same libmpv ABI boundary matched every BGR pixel
through paused subtitle styling, delay/restore and resize, with the
candidate `MPV_RENDER_UPDATE_FRAME` predicate skipping eight injected idle
wakes per candidate run. During separate uninjected stable pause and
ordinary two-second software playback, it skipped zero wakes: stable
pause produced no callbacks, and every candidate playback wake requested
a frame. This was not a compiled GPUI patch or a throughput comparison.
No production change or adoption recommendation followed.
