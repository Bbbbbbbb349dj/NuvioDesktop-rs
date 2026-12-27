# Native application milestone 17

## What changed

- **Default desktop window.** No-argument startup reads only the native frontend's bounded device-local placement file, not cloud settings, a media URL or a third-party account. The selected available display and stored floating dimensions are validated and clamped. An absent/removed display falls back to the available display; playback fullscreen and PiP cannot overwrite ordinary geometry. Normal close coalesces pending writes on a shared background writer and waits for the latest eligible geometry without running disk sync on the UI thread. A disk failure does not trap the user. An abrupt process exit or GPUI's time-limited application-quit event is not a crash-durability guarantee.
- **Remembered tracks.** Explicit choices of an embedded audio track, subtitle track, or Off are restored through the ordinary selected-profile, catalog-title, source-change and reopen flows. Numeric track IDs alone are not stable identities. Ambiguous choices are not guessed; external-caption URLs are not written into the preference.
- **Preferred caption languages.** A persisted setting now filters the actual embedded-track picker as well as added captions. Off, unknown-language and the current selection are retained where appropriate. Actual local generated media, SQLite, libmpv and pointer navigation exercise selection, source replacement, profile reopen and the filtered picker.
- **Party player chat.** A signed-in, joined member can type in the dock and explicitly send while playback continues. A focused composer consumes typing rather than issuing player shortcuts. The subsequently received peer message, acknowledgements and cleared drafts are exercised with two isolated fixture clients. This does not claim production connectivity or the separate Companion link.
- **Performance instrumentation.** The navigation benchmark starts before headless platform setup and uses the real no-argument window opener, actual settled Home paint/readback, genuine route navigation/Back and bounded resource samples. It separates an empty profile from one seeded with a synthetic local catalog, each in independent processes. GPUI 0.3.0's offscreen TestWindow does not implement native maximize, so both cases start with the same previously floating synthetic 1024×576 *device* window. This does not sample first-ever physical maximization, OS-cold filesystem startup, or hardware GPU presentation.

## Corrections observed during local verification

An initial ordinary starting-state fixture tried to exercise the shipped default maximize policy on the offscreen GPUI platform, whose zoom operation is not implemented. Production placement was left intact. The corrected fixture starts with prior floating geometry, resizes the actual window, reads the newly persisted dimensions, then reopens via the production no-argument path. Separate placement policy tests and real window-close lifecycle tests complement this specific restore case.

The first shipping-workspace run exposed a race in an existing sidecar test: after asynchronous cancellation a worker can briefly take the mutex, so immediate try_lock was not a valid assertion about shutdown. Only the test changed. The shutdown call still runs outside any Tokio runtime. The check now requires a bounded acquisition of the shared state and verifies the stopped state, cleared retirement list, and cancelled jobs. Five focused reruns passed. No sidecar production code or Tauri source was changed.

## Local measurement

Linux x86_64 debug, 1024×576, software Vulkan. Three independent processes per case with 30 actual navigation cycles each, measured after local build/test work finished. These are sample medians, not thresholds. All six raw process runs and the [summary](navigation-summary.json) are included. Display readback is not a physical first pixel. Reported RSS is the entire process, not proof of per-view leakage or GPU memory use.

| Profile case | First settled Home draw | First settled Home readback | Median per-run navigation cycle | Post-idle RSS |
|---|---:|---:|---:|---:|
| fresh-empty | 1184.8 ms | 2294.7 ms | 46.0 ms | 279.8 MiB |
| seeded | 1398.6 ms | 2257.9 ms | 91.3 ms | 307.3 MiB |

The [separate playback lifecycle trace](playback-lifecycles.json) measured real local libmpv session open/close in the offscreen window. No sampled decoded frame remained strongly held at the end; this does not certify absence of other leaks or driver/allocator cache retention. Physical devices, signed distribution, platforms and production providers still need separate testing.

## Final local checks

- Formatting and strict all-target/all-feature native Clippy passed. 129 ordinary native tests, 135 fixture-enabled ordinary tests and all **86 native-window journeys** together (222.17 s). The ordinary window policy and all three new close/drop/reopen tests passed. Existing genuine-release comparison gates remained enabled and passed.
- Nine actual decoder fixtures (16.15 s) and the separate local Usenet sidecar transfer round trip passed. Shipping frontend check/build, all 561 original Tauri/UI files unchanged, root formatting/strict Clippy and the complete workspace (2,045 passed; 7 explicitly gated). No GitHub Actions.
- Final local Windows GNU target **check**, not link or OS execution. Development Linux .deb: 30,984,028 bytes, SHA-256 `53377c2adc737c4ea6ef0947a2b958ef371b310652b4e35d9daee0049cfbea65`; exact extracted ELF `29e2a11e9d53a3a84085ed6035eef3b3910a388e6bd81c91f7afaea2e60569df`. Desktop metadata, help, isolation and nonzero no-display failure checked. No Windows/macOS installation or compositor/hardware claim.
