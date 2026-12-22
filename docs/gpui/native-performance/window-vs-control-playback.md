# Window versus no-window playback lifetimes

Four separate Linux processes, 12 open/decode/close cycles each, with window and control order alternated. All used the same generated 480×270 MPEG-4 clip, a 1024×576 viewport request, and the same portable libmpv path and test executable. The control still creates CPU RenderImage objects but has no GPUI window, device, atlas, draw or upload. No allocator trim was used.

- Test executable SHA-256: `194879a93cd2c86e30baeffaa125b8321b2d337dd250b286115858ab90beb71b`
- Generated media SHA-256: `19169a978e7d75e1890052a3d714d1c63057e9c84f9b8b6be368cdc3125a9276`

RSS is VmRSS; memory values are KiB and show initial → final. First advancing is median milliseconds, and total test wall time includes setup and teardown. Each cycle waited for an actually decoded frame and at least 180 ms of playback.

| Run | RSS | Anonymous | File PSS | Shared PSS | Threads | FDs | Final sampled owners | Quiescent closes | First advancing | Test wall |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| window-1 | 209,152 → 411,004 | 54,232 → 181,444 | 154,853 → 229,093 | 20 → 20 | 53 → 53 | 21 → 21 | 0 | 12/12 | 309.5 ms | 5.54s |
| control-1 | 44,508 → 203,688 | 7,088 → 110,048 | 38,280 → 93,407 | 0 → 0 | 4 → 4 | 10 → 10 | 0 | 12/12 | 282.5 ms | 3.88s |
| control-2 | 44,764 → 201,524 | 7,088 → 108,096 | 38,536 → 93,195 | 0 → 0 | 4 → 4 | 10 → 10 | 0 | 12/12 | 274.5 ms | 3.82s |
| window-2 | 209,204 → 409,472 | 54,068 → 179,972 | 155,069 → 228,989 | 20 → 20 | 53 → 53 | 21 → 21 | 0 | 12/12 | 285.5 ms | 4.95s |

## What this isolates

The no-window control still added 156,760–159,180 KiB RSS and 101,008–102,960 KiB anonymous memory. Thus the GPUI window/atlas is not necessary for substantial growth. Window runs added 200,268–201,852 KiB RSS and 125,904–127,212 KiB anonymous memory. Their RSS growth exceeded the controls by 41,088–45,092 KiB across the observed range; that difference is associated with these run modes, not proof of an atlas, allocator or driver leak. Startup, image-consumer cadence and process-wide caching differ. Every run returned to its own thread and fd baseline, with zero final sampled CPU image owners. These probes cannot attribute resident pages to specific live objects or show an eventual plateau.

## Separate GPUI 0.3 copy finding

The libmpv buffer moves into Frame/RenderImage without a second full app-side copy. GPUI borrows those pixels when painting, but the WGPU atlas creates owned pending-upload bytes before flushing to Queue::write_texture; the RGBA path also swizzles. Current public APIs do not expose safe buffer reclamation or a portable texture import. An upstream owned-image pending upload could remove the CPU copy for matching BGRA without mutating live images.

A separate optimized Rust microbenchmark ran 60 operations for each case on initialized 33,177,600-byte synthetic 4K data, with black_box holding the output observable. A standalone Vec copy took 1.861–3.899 ms/op, copy plus swizzle 6.572–6.998 ms/op, and the Arc ownership handoff was below 1 μs at this reporting precision. It measured CPU copying only, not a GPUI render, texture upload, hardware decode, real 4K playback or FPS.
