# Repeated native playback close

`apps/desktop-gpui/tools/profile-app.sh --playback` generates an eight-second,
480×270, 24 fps MPEG-4 fixture. One isolated local profile and one native GPUI
window repeatedly open the file, observe an advancing decoded frame, return to
the same Home, and sample the process. This measures a software-rendered Linux
fixture, not GPU memory or platform-wide behavior.

In the initial twelve-cycle run, all sampled weak `RenderImage` references were
released by the final observation; threads and file descriptors returned from
53/21 to 53/21. **Process RSS nevertheless rose from 245,904 KiB to 447,296 KiB.**
The earlier immediate per-cycle samples often saw a decoder teardown still in
progress (one sampled frame, ~72 threads), so those immediate values alone cannot
identify a leak or establish that a cache/allocator explains the increase.
Full measurements: [initial run](m10-playback-immediate.json). No shipping allocator
or playback setting was changed in response to that observation.

## Matched diagnostic binary: settled RSS and optional trim

Two isolated sequential runs, same generated 480×270 clip and binary
SHA-256 `411c49664d9da09bbf625b1826f3458c4e6e2c62bc52e8f2e1a80a94543ee0c3`.
Both finished all 12 closes and retained zero final sampled frame owners.
The binary inode, modification time and hash did not change across runs.
Raw reports: [default](playback-quiescence-0.json) · [optional glibc trim](playback-quiescence-1.json).

| Mode | VmRSS initial → final (KiB) | Anonymous initial → final (KiB) | File PSS initial → final (KiB) | Final threads / FDs |
| --- | ---: | ---: | ---: | ---: |
| Default, no trim (28.92 s) | 209,360 → 374,960 | 53,896 → 169,812 | 153,601 → 204,092 | 54 / 21 |
| Optional trim (5.87 s) | 208,988 → 389,124 | 53,932 → 166,576 | 154,372 → 221,440 | 53 / 21 |

The optional run met the ownership/thread/FD gate at all 12 closes. Comparing
anonymous KiB immediately before and after each trim identifies 3,032–7,556 KiB
reclaimed per call. This establishes some glibc-reclaimable capacity, but the
anonymous growth persisted even in that run. The default run missed the full
quiescence threshold at all 12 per-close samples and still had one extra thread
at final sampling; process totals and run times are not a controlled comparison
of enabling trim. File PSS also increased; it is not itself evidence that a
particular library or renderer resource leaked.

Weak owners track sampled Rust image lifetimes, not GPU or software Vulkan
allocations. GPUI defers image-atlas removal while frames still reference a
tile, and the WGPU backend polls deferred texture reclamation. Neither
smaps nor a successful trim labels renderer, decoder, allocator arenas or
other anonymous mappings. The residual growth remains unresolved; these
data don't justify a production trim or allocator change.
