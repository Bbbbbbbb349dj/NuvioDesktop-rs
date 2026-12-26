# Native GPUI migration checklist

Sidebar now falls back to TopBar below 768 logical dp, without changing the saved preference. The picker shares the switcher's blank-name fallback. [Release observations and component checks](docs/gpui/native-responsive-shell.md). Current [add-on sync checks](docs/gpui/native-account-sync/README.md#checks) use a simulated account. Live account restoration still needs verification.

A screen-by-screen comparison with the desktop release lists 97 findings, their size and an order of work. Fixed ones carry a **Status** line. [Parity audit](docs/gpui/audits/2026-12-22-parity.md).

Streams now lists each source as it answers instead of waiting for the slowest one, keeps a finished search for 15 minutes, searches built-in Usenet and the enabled plugin providers with the addons, chooses a stream automatically as the release does, and checks and opens torrents through the profile's debrid account. The shared core is level with NuvioDesktop-rs `main` at `78653278`. The journey Home → Details → Streams → playback → back was exercised in the real app on Windows 11. [Behavior, evidence and gaps](docs/gpui/native-stream-search.md).

The installed Addons manager now uses the release's wide Settings drawer or compact standalone shell. Across seven viewports the three empty-state card bounds matched exactly; installed-card edges were within 2 px in matched detail crops. This is display/interaction work, not cloud add-on restoration. [Evidence](docs/gpui/native-addon-aspects.md).

Sign-in and profile selection now follow the release's narrow-window geometry. Across seven matched real release/component viewports the sign-in primary was within 2 px, and the five-profile picker scrolls to Manage. See [account sync](docs/gpui/native-account-sync/README.md) for subsequent work on restoring add-ons. [Measured results and boundaries](docs/gpui/native-account-aspects.md).

**Current dedicated-repository status:** [native acceptance dashboard](docs/gpui/CURRENT.md). References to the Tauri fallback describe the retired client at `06c23b6`. Older M1–M17 entries retain their original scope. Newer source-only milestones are not evidence of a current packaged runtime.

Person now uses actual native responsive profile/credit layouts. At two matched viewports versus fresh 0.1.44-beta captures, 40/40 measured artwork geometry edges were within 2 px, but only 33/60 measured text edges were. [Evidence, limitations and reproduction](docs/gpui/native-person.md).

Credential-field edits now clear stale auth errors without clearing pending-operation or confirmation status, and valid submissions release native input focus. Five isolated GPUI input/focus tests passed; the previous integrated fullscreen/auth journey is still unverified. [Details](docs/gpui/native-auth-input.md).

Home now offers an eligible interrupted internal playback once, using a bounded transactional profile marker and an explicit current-target recheck. Fourteen native component/SQLite tests passed; the real application startup and release/native screenshot pair remain unverified. [Implementation and evidence](docs/gpui/dedicated-resume-on-launch.md).

Expanded Saved posters now support right-click, hold and Shift+F10 actions, precise local movie watch state and removal, with current profile/source/row checks inside the transaction. 44 isolated native test executions and strict Clippy passed. Full-app and paired original verification remain open. [Evidence and limitations](docs/gpui/native-library/README.md).

Stream selection now opens immediately from Details, with four native loading cards and distinct empty, unavailable and failed states. Keyboard, pointer, download and party actions bind to the current title, episode, row and profile; refresh can cancel a pending lookup. Four isolated native tests passed. Actual full-app navigation/playback and paired reference-screen measurements remain unverified. [Implementation and evidence](docs/gpui/native-stream-status.md).

Native Catalogs now has its own Settings route, local live names, grouped drag with edge scrolling, immediate Reset and interleaved Home projection. Twelve real GPUI/SQLite component tests, seven projection checks and two reproducible native component frames; full app/host and matched original-frame verification remain open. [Evidence and remaining differences](docs/gpui/dedicated-catalogs.md).

Expanded local Saved shelves now open the release-style continuous virtualized catalog when a category has >18 titles. Four real GPUI component checks and four SQLite scope checks passed locally. Full-app workflow, matched release/native screens and the expanded long-press action sheet remain open. [Evidence, reference and limits](docs/gpui/native-library/README.md).

Windows GPUI playback has distinct diagnostics for absent, conflicting, unloadable and incompatible runtime bundles. The selected adjacent libmpv must match the loaded path, export the required render functions, and report client ABI major 2. Eight isolated tests and Windows MSVC target checks passed; no new native Windows build or portable ZIP was produced. [Windows runtime discovery](apps/desktop-gpui/src/player/runtime_discovery.rs).

## Dedicated app: Home loading, shelf gestures and Windows release gate

Native hero loading and directional Home shelves are implemented in source. Strict isolated native Clippy and 20/20 component tests passed; the previous Windows EXE does not contain these changes. App-wide rebuild, physical Windows input, matching full-screen captures and extract-and-play package verification are still pending. The original desktop’s 320-ms loading transition now fades only the noninteractive skeleton; the full combined isolated UI suite is 23/23 and strict Clippy passes. There is still no new Windows build or matched whole-screen capture. The bare EXE is **not** a self-contained release. See the [evidence and remaining acceptance gates](docs/gpui/dedicated-home-and-portable.md).

## GitHub Actions

The [four shared workflows](README.md#manual-github-actions) are **manual only**.
Agents may run the smallest relevant job or create a temporary workflow.
Check locally first and
reuse matching artifacts where possible. Clean up after one-off runs. No
Actions on the old repository.

## Dedicated verification follow-up: synthetic Auth submission and native journey receipts

- The old Windows EXE is an offline-only console-subsystem build. The new GUI-subsystem source and separate opt-in Windows public-client configuration are already in the preceding work; this verification-only change does not change either Windows executable or contact any live account service.
- macOS ARM64 at `60d36205`: [actual nine local decoder fixtures passed in 20.03 s](https://github.com/haaihond/nuvio-gpui/actions/runs/51035945962/job/157571649412). Other platforms and physical/HDR playback are separate.
- Linux [combined one-process native journey check](https://github.com/haaihond/nuvio-gpui/actions/runs/51035946021/job/157571649041) remained unresolved: `malformed-result`, not a pass count. The revised reporter preserves combined status, separates native stderr from libtest stdout, pins the exact test executable and optionally checks each independently discovered ignored positive native identifier exactly once. A failed/unresolved batch cannot become green because of independent results. Twelve parser tests and generated Rust-libtest checks distinguish 86/86, malformed group output with 86/86 isolated, and a real isolated 85/86 failure. These local parser fixtures do **not** establish application results.
- The separate Linux synthetic lane now expressly tests the actual email/password form against **only** a disposable local GoTrue-compatible positive password-grant contract. The no-other-network namespace, verified owned active window, exact fixed labels, native field input and separate fake client key are mandatory. No production service/credentials are present; the Windows operator-configured artifact still **never submits** credentials in CI. The synthetic grant is narrower than a completed profile session or persistence/login against Nuvio. Twelve OCR and nine contract unit tests passed; the actual native interaction must pass on its own.
- The independent full-app acceptance review is still pending, not passed.


## Current repository and acceptance boundary

Development continues on `main` in the dedicated `haaihond/nuvio-gpui` repository. Historical references below to pushing only to `gpui` and not using Actions described the source repository and its old process. Never push to or dispatch workflows on the source repository as part of this migration. On this new repository, fast-forward milestone updates are authorized. Do not force-push or publish a release as a side effect of verification.

The restored source baseline is M17 (`ce51e1eda94bf6b13a13f87cba831d9e9dbceb82`). Later local experiments, prior session notes and passing isolated tests are not present merely because they were reported. Recovered changes must be reverified against this tree. The full-app acceptance gate still requires an independent critical review, a score of at least 8/10 and no missing required areas. No final grade has been awarded.



Baseline: `gpui` at `dd3ba1ad`. Visual/behavioral reference: [NuvioDesktop 0.1.44-beta](https://github.com/NuvioMedia/NuvioDesktop/releases/tag/0.1.44-beta), commit `e0625970a7e5770780c90afb5daf435492607394`. The shipped Tauri workspace is the functional fallback, not evidence that a feature works in GPUI. Keep platform, viewport, fixture, commit and result with each claim. No production accounts or private libraries are needed for the local playback fixtures.

### Dedicated-repository verification checkpoint

- **Private owner-requested Windows account variant:** [Build variants and authority](docs/gpui/windows-build-variants.md). The optional separately named Windows EXE pins only the operator-published HTTPS origin and client publishable key (`NuvioMedia/self-host` 30f15680, public example blob 21ac375b). Six offline synthetic configuration checks passed. The ordinary local-only build remains distinct. The official-config CI build verifies both intended public strings are compiled in, all 16 real shaders and the fixed GUI subsystem/CLI before retaining its test artifact. The live-window probe uses a fresh runner profile and exact executable outbound block; it never enters credentials or submits sign-in. A second isolated test uses fake loopback config to exercise login UI. Actual builds, GUI observation and real-server authentication are separate scopes. No live authentication test is authorized or claimed.

- **Windows extra console:** [Exact baseline and independent native MSVC proof](https://github.com/haaihond/nuvio-gpui/actions/runs/51035278590/job/157569385629) confirmed the previously delivered f1ef binary is PE subsystem 3, which opens a console when double-clicked. The new production Windows release selects GUI subsystem 2. Only explicit CLI help/invalid-argument paths can attach to an existing parent console; ordinary launch cannot allocate or attach one. The native isolated pair confirmed redirected `--help`/0 and invalid-option stderr/2; the full EXE header, redirected CLI and actual no-argument window checks are pending the signed-toolchain native build. No replacement is claimed until they pass.
- The ordinary desktop build still has no server config: it opens local profile 1 without presenting login. Cloud-enabled builds require an intended public client URL/key pair at compile time. Without a saved valid session that variant presents login; neither environment changes at launch nor deleting local data enable it in the local-only binary. Never embed privileged service keys or real user credentials.
- Windows decoder verification previously stopped **before** running media: the old preflight interpreted a blank repo-level SigLevel as missing trust rather than inheritance. The new read-only policy evaluator checks the explicit global signature/trust policy and every effective repo setting; ten synthetic positive/negative inheritance cases passed. No runtime is accepted without requiring trusted signatures. Native rerun required.

- **Actual packaged X11 PiP and fullscreen:** [Moving-video probe](https://github.com/haaihond/nuvio-gpui/actions/runs/51032709726/job/157560562037) observed alternating synthetic red/blue frames in the 1024×576 main client; in 1600×980 fullscreen with confirmed window-manager state; after restoring the exact original size; in a distinct visible PiP window owned by the same native process; and again in main after closing PiP. Normal WM_CLOSE exited 0. No physical GPU, HDR or other platform PiP claim. The separate Settings path opened the real Settings root, but stopped early on OCR segmentation before the Account page. The next verification navigates via the real default Look → You category choice. Home/Wayland body checks are still unverified.
- An additional typed public Search-results observer uses the existing documented `owl` fixture, pinned genuine reference, six anchored regions, and independent positive OCR of both images. It reports scoped pixel fraction for observation only. The historical 1.69625% is not a new cap, and this observer never waives the existing strict five-state gate.

- **Integrated 25c03a9a identity gate:** [Strict five-state paired rerender](https://github.com/haaihond/nuvio-gpui/actions/runs/51030329000/job/157552421492) kept all four startup wordmark and arc bounds within two pixels across the tested phases and widths. The native fallback is now correctly sized, but still does not match the reference art: scoped pixel difference **increased to 9.35–9.49%**, from 7.57–7.71%, versus the untouched 0.6% cap. Search did not improve on this system-font host: 4.562% vs 3.5%, right support-text extent +39 px. All five strict states remain red. See the [current numerical receipt](docs/gpui/dedicated-five-state-brand-fallback.json) and retain the [pre-change baseline](docs/gpui/dedicated-five-state-receipt.json).
- **Apple Silicon real window:** [macOS 15 native cold start](https://github.com/haaihond/nuvio-gpui/actions/runs/51032069906/job/157558364858) reassembled the valid bundle including its license, verified the exact `2ca3db3a` binary, launched it with no arguments under direct network denial, observed an owned on-screen normal Quartz window and completed a normal AppKit quit with status zero. Window mapping and the separate nine-fixture native decoder proof do not establish video painted to that window, hardware playback, full navigation or notarization.
- The new Linux functional job independently discovers and runs the existing 86-or-more `real_desktop_` opt-in GPUI workflows inside a loopback-only kernel namespace with disposable storage, synthetic services and a generated chaptered video. It reports only identifiers and result counts, never screenshots or raw runtime logs. The actual hosted result is pending.

- **First native Wayland session:** The [headless Sway/Wayland run](https://github.com/haaihond/nuvio-gpui/actions/runs/51031454287/job/157556270709) launched the authenticated Debian executable without args, with no X11 display, and observed the sole visible focused native xdg-shell client owned by that exact process. It exited zero via normal xdg-shell close. The job still **failed**: OCR did not establish the fixed offline Home empty-state copy. X11 also failed the initial Home predicate before going into Settings; its single matched body word was not a sidebar click target. Do not count those routes as passing.

- **Windows x64 real window:** [Windows Server 2022 native GUI runner](https://github.com/haaihond/nuvio-gpui/actions/runs/51031248085/job/157555553789) launched the `2ca3db3a` native executable (`c6ad33e9d54ef4be633c5fd8d5a181816ad5fad873bb7b67bec420eaf6ee01c0`) with no arguments, a minimal credential-free child environment and a scoped outbound block. The launched process owned the stable, visible, uncloaked 1024×705 Win32 client. It exited normally with code 0 after WM_CLOSE. This proves native startup and close, not painted content, routes, decoder or hardware playback, touchscreen or installer. The initial paired macOS GUI probe stopped before launch because the minimal checkout lacked the tracked and approved bundle ICNS; the revised sparse checkout selects only that needed icon.

- **Apple Silicon real media:** [native build and decoder run](https://github.com/haaihond/nuvio-gpui/actions/runs/51025280856/job/157550184649) on `90eb27be` passed **9/9 real generated-media tests in 18.99 s**, including UHD surface, seek/resume, subtitle controls and error recovery. The loaded arm64 Homebrew libmpv 0.42.0_1 library identity was verified (SHA-256 `63b397133e9548b01c82d98e3a70343804548fc92c5c8bb86dd6a7495799dbd6`). This does not establish hardware decode, HDR, a GUI, device audio or released-app packaging. Two isolated cold-start GUI probes replay the earlier known Windows/macOS binaries; they require a positively owned visible normal window and normal close. Their native host results are pending; no raw output or screenshots are shared.

- **Native fallback identity and optional installed Inter (component only):** Startup, authentication, Profiles and the idle player now share a native lockup made of the existing cleared square icon and ordinary “Nuvio” system-font text. Four isolated GPUI 0.3.0/WGPU checks passed (font policy, shaping, raster, component). At 1× 1024×576 and 720×576 the candidate measured 153×45 ink versus 45×45 with the solitary square and 155×49 in the genuine release. All four component edges are within 2 px; this is neither matching artwork nor a whole-screen pass. Already-installed Inter improved average width error across 13 sampled original text roles from 3.74% to 3.40%; it is not installed or bundled by this repository. Integrated app/platform builds and the strict five-state measurement on this change are still pending.

The bounded M17 source snapshot is `96a43008`. Its complete 1,502-file tree was checked against the import allowlist and expected Git modes/object IDs (1,469 exact source matches). All 46 native literal Rust asset includes resolved. [Import differences](docs/archive/MIGRATION_BASELINE.md) remain open parity gaps; old image fixtures and unbundled fonts have not silently been treated as passing.

- Eight fresh genuine 0.1.44-beta Linux release frames (shell, Search variants, four startup states) were reproduced from the pinned package and checksum-verified compiler inputs using synthetic data and offline process isolation. A strict paired job for Search/no matches and four startup phases re-renders both applications. It fails on missing inputs, geometry over two pixels or excessive scoped pixel differences; it stores only a numeric report. A reproduced reference on its own is not a native match.
- At `9e8413b2`, the [Apple Silicon runner](https://github.com/haaihond/nuvio-gpui/actions/runs/51018819734) linked the release ARM64 Mach-O. Its first post-build architecture probe used the wrong argument order, so its CLI and bundle were **not** verified in that attempt. Future probes check `lipo -archs`, execute both standalone/bundled CLI and validate the bundle plist and extracted executable. Neither CLI probe proves a GUI session or media playback.
- **Linux x86-64:** [first native job](https://github.com/haaihond/nuvio-gpui/actions/runs/51018819720) passed 130 ordinary tests and 9 real decoder fixtures (including software UHD). The no-argument window and actual rendered red/blue video were observed on X11, then closed cleanly with the window manager. These are not physical-GPU or Wayland results.
- **Windows x64:** [native build](https://github.com/haaihond/nuvio-gpui/actions/runs/51018819734/artifacts/17531762802) linked with the installed Windows SDK 10.0.26100.0; all sixteen D3D11 shader containers and the CLI invocation passed. The executable SHA-256 is `749e2ab43fd629c56aa2fd7c72e5e278889ec36d412559431da3f5f2bd4f7301`. Its developer artifact does not bundle libmpv. Window presentation/installer and hardware decode remain unverified.
- **macOS ARM64:** the [corrected job](https://github.com/haaihond/nuvio-gpui/actions/runs/51020396237) verified both CLI entry points, the architecture, bundle plist and exact staged binary. Raw executable SHA-256 `ec1202cf6bf01064bdef96954d1082f3eb74257325fecf2f254e504a0555da9b`. This was not a signed/notarized release, desktop session or hardware decoder check.
- Native host media tests use generated files and test-only authenticated package-manager runtimes. They require every named case, both resolutions, and canonical identity of the actual library loaded by the process. Runtime libraries are not included in build artifacts. Do not count a queued, failed, or absent decoder job as a media pass.
- **First measured visual gate:** [five paired states](docs/gpui/dedicated-five-state-receipt.json) at `2ca3db3a`. Both app fixture tests succeeded; the actual visual gate failed in all five states. At all four startup phases the square fallback image is 110px narrower than the genuine release mark, while the rotating arc fits the 2px edge budget. Search fill/card/clear fit; the right edge of query, title and support text miss by 3/7/39px. Scoped changed fraction 4.56% vs 3.5% allowed. No thresholds have been widened.
- The [Linux development package](https://github.com/haaihond/nuvio-gpui/actions/runs/51024201746/artifacts/17533988481) at `7280d462` is a 21,727,924-byte amd64 .deb, glibc >= 2.39. The extracted ELF matched the tested binary byte for byte (`890bb54ea1e1556ca1b6ee1d506fea4d7ba4cbd72bd353d7392e340cfb12ce54`). The first packaged profile-navigation check incorrectly expected a source fallback label rather than the dictionary's “No content sources”; it did not prove the route. Replay pins the same development artifact and checks actual shipped labels inside an isolated loopback-only X11 environment.
- Retained Tauri fallback [scoped check](https://github.com/haaihond/nuvio-gpui/actions/runs/51025644055) built the production Svelte frontend with zero diagnostics and compiled the Linux Tauri test target. Two new controller sound tests passed. This was not a whole fallback-workspace regression suite or Tauri window launch.
- The replacement controller earcons passed two isolated Rust unit tests; Tauri/audio-device behavior was not verified by those tests. The older project still retains its original code and assets. Full migration, release and independent review remain open.

## Read this first: current acceptance boundary

**This branch is a working native application, not a certified release.** Start
with the latest numbered milestone at the bottom, not the historical checklist
below. No argument opens the native application through its normal startup
flow; the old Tauri application remains available separately.

| Before declaring the migration complete | Evidence and remaining gate |
|---|---|
| A person can install, start, choose a profile, find a title, open a real source, play, navigate back, restart and resume | Linux isolated GPUI/SQLite/provider/libmpv journeys are exercised. Also run the packaged app through the OS on Windows, Linux X11, Linux Wayland and macOS. A cross-target type-check or headless draw does not prove that installer, compositor, audio device or presentation path works. |
| Every original screen/action works against the real native backend | Use the [domain-by-domain coverage map](docs/gpui/native-coverage/README.md), [parity ledger](PARITY_LEDGER.md) and latest milestones together. A row is not done because it renders, has controls or passes a service test alone. Distinguish selected-profile local behavior, actual loopback protocol behavior, and untested live integrations. |
| Original visual states and interactions match | Use the pinned 0.1.44-beta package at matching viewport, scale and state, raw screenshots, named bounds and pixel metrics. Record material differences and unchecked animations/keyboard/scroll independently; do not score inferred or unpaired screens as passing. |
| Native performance, deployment and device capabilities hold | Keep local development/deb evidence separate from production installers, updates, hardware decode, native GPU presentation, 4K frame pacing, fullscreen/PiP, HDR and physical controllers. See [platform evidence](docs/gpui/native-platforms/README.md) and [performance](docs/gpui/native-performance/). |
| Independent acceptance | Only when the full definition is met, ask a fresh reviewer to run the application against it and grade it out of ten. Missing required areas or a score below 8/10 require fixes and another independent review. An implementation milestone is not this review. |

Historical milestones explain what changed and what was unverified **at the time**.
Later evidence supersedes earlier gaps only for the exact scenarios exercised.
Run verification locally; only fast-forward updates to `gpui` are allowed.
Do not dispatch GitHub Actions or modify `main`.

## Full application: first functional route (2026-12-20)

**Status: in progress, not the finished application.** Base player milestone: `85ff59f1`. The no-argument executable now starts the native application; explicit media arguments still open the standalone player. No Tauri window, webview, Node runtime or fabricated catalog data is used in production.

| Milestone | Implemented and exercised | Still required for acceptance |
|---|---|---|
| Startup and identity | Isolated Linux local-mode startup opens Home with the existing SQLite backend. Cloud mode uses Accounts, PIN verification and scoped account handles. | Runtime tests for real account services, restore/offline and every onboarding/profile-management state; match release layout. |
| Browse and library | Enabled real addons provide catalog shelves, search, details, episodes and streams; saving a title persists in the shared library. Search respects the existing profile privacy setting. Provider artwork uses the local target guard, bounded decoding, viewport clipping and per-session caches. | Complete hero/trailers, browse filters/sorting, collections, recommendations, art sources, virtualization and scroll restoration; measure each release state. |
| Integrated player | Direct HTTP(S) source, sanitized headers, shared resume state, embedded libmpv, Escape returns to the originating stream screen. Local files remain an explicit user action. Playback inputs are ordered with bounded buffering, coalescing for adjacent absolute sliders and visible overload feedback. Shutdown waits for progress writes. | More playback engines, stream switching, next episode/autoplay, complete remote sync, native GPU presentation, hardware/HDR/performance and platform certification. |
| Regression | `tools/verify-desktop.sh`: 1024×576, 1×, Linux GPUI headless Vulkan, fonts, real HTTP → SQLite → mpv frames → saved watch progress. Captures Home, Details, Streams, Player, Library, History, Search, Discover, Addons and Settings. Isolated generated content only. | These are smoke captures, not release parity measurements. Mouse/key coverage per screen, resize/scroll/focus and 1–2px upstream comparisons remain open. |
| Further migration | Fallback Tauri remains in place. | Settings subpages, downloads, account/sync, integrations, watch parties, installers, updates, deep links, native OS verification and independent final acceptance review. |

Ordinary Linux no-display startup returns failure, not a misleading successful launch. This host cannot open a compositor's X11 listening sockets. Do not equate headless Vulkan playback with a working compositor or hardware acceleration. See [the runnable smoke and its limitations](apps/desktop-gpui/README.md#native-application-verification). Retain and expand this checklist through every milestone.

## Native identity, input and shell (2026-12-20)

- [x] Guest authentication with the actual Accounts repository, first-profile creation, native profile creation/edit/delete confirmations, primary-addon inheritance, manual switching, remembered profile selection, PIN verification and sign-out. No-argument data-path selection follows the shipping OS storage rules.
- [x] GPUI native text/IME handler: UTF-16 ranges, marked text, pointer and keyboard caret/selection, clipboard protection for PIN/password, bounded editable fields. In a rendered guest session, dispatched keystrokes created a real profile, including extending and shrinking a selection before submission. Sign-out demonstrably prevented an old database handle from reading the account.
- [x] Four real main-tab SVGs, 68/192 dp adaptive rail with 56 dp rows, optional top bar and per-profile layout/AMOLED preferences. The shell disappears behind Details/Streams. On a headless 1024×576 Vulkan surface, mouse clicks hit the original Home/Library tab positions; all four selected 38 dp pill bounds matched source coordinates exactly. These are source-derived anchor checks, not whole-screen parity.
- [x] Real remote poster bytes acquired through the guarded image loader, decoded off the UI thread and color-checked in the actual frame. Resetting the profile discards previous pending requests and atlas entries. Immediate Home/History/source reads wait on outstanding progress writes without blocking the render thread.
- [x] [Unmodified screenshots, source anchors and reproducible commands](docs/gpui/native-flow/README.md). GPUI formatting, strict all-target lint (including offscreen fixture), 17 ordinary tests and two full app smoke scenarios passed on Linux. Root strict Clippy also passed with its pinned 1.99.1 toolchain.
- [ ] Native desktop compositor/input methods, remote sign-in/PIN flows, official avatars, full visual/state/animation comparisons, full Home layout, downloads, provider engines, sync/parties, release packaging and independent final acceptance remain outstanding. Use only disposable account fixtures for tests.

## Native app expansion: working checkpoint (2026-12-20)

Continue from the latest verified `gpui` commit. Do **not** use or trigger GitHub Actions for builds/tests/verification. Use local native builds, isolated fixtures, hardware where available, and distinguish untested environments. Keep branch updates fast-forward only and skip CI on subsequent milestone commits.

- Latest published identity/shell milestone: `3a53aaef47eca77610b527faeaa8d4abf8c881f5`. Root checks there used Rust 1.99.1, UI pnpm check/build, and the complete 2,024-passing / 7-ignored root test run. The separate GPUI workspace uses 1.100.1.
- Actual release references now runnable: `apps/desktop-gpui/tools/reference-app/` loads classes from the checksum-verified official Linux package into a real ComposeScene/Skia renderer with disposable states. Compare raw originals with unmodified native screenshots, not with recreated browser layouts. Profile picker and four selected navigation slots measured within two pixels at 1024×576. This is not a whole-app sign-off.
- Native Home now renders original catalog-backed hero/seeded ordering, guarded poster/logo loading, rotation/swipe, metadata + View Details, source-derived gradients, and scoped catalog visibility/order settings. At 1024×576 with one provider movie the settled title/CTA/immersive glyph measured within two pixels of the packaged release; shelf spacing and multi-state, responsive, trailer and scrolling comparisons remain open.
- In progress, not yet a signed-off milestone: addon-backed Discover filters, genre-aware paging, virtualized grids, provider search debounce; real watched/progress actions, linked Details/Streams; persisted collections and progressive offline transfers (protected/signed data not persisted); native Watch Party lobby/chat/permission checks; profile settings and shared secure-state setup. Preserve the shipping app and existing disk formats.
- Targeted evidence: five real FFmpeg/libmpv tests passed on Linux including chapter seek, embedded language selection, recovery and an actual 3840×2160 frame. Synthetic authenticated party RPC/guard + native lobby/chat input passed. Real signed local HTTP transfer → isolated SQLite → byte-identical managed file → libmpv decode passed. Settings mouse/IME changes/persistence and account-bound cloud library RPC tests passed. No live personal account, production keys, external media swarm, NNTP service or physical HDR was accessed.
- **Open acceptance gates:** pull the current latest checks; do not promote the new milestone before a passing actual episode/next-source click flow and strict combined crate checks. Finish identity-safe credential initialization, scoped content/engine services, release-matched remaining screens, firmware/device and packaging tests, and an independent fresh critical review over all requirements. Unverified Windows, macOS, physical Linux X11/Wayland, PiP and HDR are not successes. Do not equate any source-only or offscreen result with a native OS run.

## M3 – Native viewing, collections, offline media and settings

**Local Linux verification, 2026-12-20.** The third milestone was built and tested from a separate frozen copy of the exact source. It is not a finished replacement for the Tauri app.

- `cargo fmt --all -- --check`, strict locked all-target Clippy (including the offscreen fixture feature), and 35 normal tests passed in the GPUI workspace. Seven media/performance tests are opt-in, not blanket passes. `tools/verify-desktop.sh` separately passed all six native GPUI scenarios with actual pointer/text events and SQLite; `tools/test-playback.sh` passed five real libmpv media scenarios.
- The release reference harness uses the official checksum-verified 0.1.44-beta Linux package, Compose/Skia renderer and disposable data. [See the authentic reference screenshots, native captures and measurements](docs/gpui/reference-app/README.md). Two-profile picker and active rail anchors are within 2 px; Home differs on the shelf heading, and the other screens remain under comparison. None of these validate a physical compositor.
- Verified end to end: profile startup → catalog Home → Details → Streams → real playback; manual chapter skip; alternate source at saved position; next season/episode through the actual Play card and source drawer; back and persisted watch progress. Raw local playback opened from Settings selects the profile's real embedded audio language. Automatic next episode, external subtitle discovery and native zero-copy presentation are not claimed here.
- Working local data: profile-isolated library, collection editing/order; real HTTP downloads can pause/cancel and finish to a managed path, then decode the byte-identical file. Expiring URLs and sensitive headers are not persisted. Home catalog preferences, display theme, playback choices and guarded manual account-library sync work against disposable storage / simulated RPC; third-party OAuth and scrobbling were not tested.
- Secure initialization is shared by the fallback and GPUI entry points; if the OS secret store cannot provide a data key, secret writes fail rather than falling back to plain text. Verified injected-key seal/reopen, unchanged non-secret operations, permissions and 31 storage tests. Real user keychains and production accounts were not used. Synthetic signed-in Watch Party lobby, chat and host/follower permissions work; do not infer a live multi-device or external-service test. The Linux torrent library loaded locally; no public swarm was contacted.
- **Next:** release-matched Search/Addons/Library/Details/Streams states, native app-link delivery and packaging, local Usenet engine playback, autoplay and addon subtitles, remaining feature ledger, per-screen accessibility/interaction/viewport evidence, hardware/OS runtime verification, then an independent critical review (8/10 or better and no missing requirement). Keep all testing local, all branch updates fast-forward only, and the shipping fallback intact.

## Player audit and gate

- [x] Inventory the existing isolated GPUI window, libmpv event and render threads, latest-value frame transport, playback snapshots, native HUD, keyboard controls, two-window PiP and release HUD measurement scripts.
- [x] Identify the original bottleneck: software decoding by default plus a constant 1280-pixel longest edge, independent of physical display size or PiP. Every presented frame still requires conversion and an upload to GPUI's image atlas.
- [x] Add physical-viewport-aware Fit/Fill geometry with a strict DCI 4K memory ceiling; allow copy-capable hardware decode with software fallback and a diagnostic override. Keep the rendering/session work off the UI thread; retain only the latest viewport. See verification below.
- [ ] Efficient native GPU presentation. GPUI 0.3.0's public `surface` element accepts a CoreVideo buffer on Apple platforms; the public enum has no Linux or Windows texture import. Evaluate a compositor-specific surface backend with explicit frame ownership, synchronization, fallback and teardown, rather than relabeling BGRA uploads as zero-copy. Preserve the same GPUI controls and accessibility.
- [ ] Measure sustained 4K playback, startup, CPU/GPU, frame pacing, resident memory and repeated teardown on representative hardware. Remain explicit about decoder, presenter, device, transfer function and OS; an 8-bit SDR path is not HDR proof.
- [ ] Complete subtitles (visibility, timing, style, external tracks), audio settings, chapters, resume, episodes, next episode, intro skip, source selection, retry/error recovery, full overlays and translated labels through shared services.
- [ ] Validate PiP/focus, fullscreen, source switches, resize across monitors/DPI, paused redraw, keyboard, subtitles, sync and shutdown on Windows, macOS, Linux X11 and Wayland. Require actual audio/video and HDR-capable hardware before declaring the player production-ready.

## App migration sequence

| Milestone | Required outcome before sign-off | Status |
| --- | --- | --- |
| Shared design system | Release-derived fonts, icons, theme tokens, focus, reusable sheets/cards/controls, bounded image cache, virtualized rows | Open; existing player assets are not a complete design system |
| Shell and onboarding | Native navigation and first-run flows, profile-specific routing and back behavior | Open |
| Home | Hero, trailers, rows, continue watching, animations and focus restoration | Open |
| Search, Discover, Catalog | Input, results, facets, pagination, virtualization and state restoration | Open |
| Details and streams | Seasons, episodes, stream selection, playback handoff/return and source policy | Open |
| Library and downloads | Collections, history, offline states, actual persisted actions | Open |
| Settings and accounts | Themes, isolated storage/credentials, profiles, addons and integrations | Open |
| Remaining parity | Map every module in PARITY_LEDGER to a GPUI entry point, including sync, tracking, watch party and supported engines | Open |
| Distribution | Native packages, updater, deep links, platform integration, clean install/upgrade/uninstall and CI | Open |

Reuse the existing Rust backend; extract framework-neutral services from Tauri boundaries only as needed. Do not initialize production stores for fixture runs, add GPUI to shared crates, remove the Tauri fallback, or infer native compatibility from compilation.

## Visual evidence protocol

For each migrated screen, record the release source, fixture, scale, viewport and interaction state. Capture both implementations at matching sizes; inspect anchors and full images (geometry, baselines, gradients, colors, radii, icons and spacing). Compare hover, keyboard/focus, scrolling, responsive transitions and animation separately. Report measured deviations instead of assuming 1–2 px fidelity. Existing `tools/test-window.sh` and `tools/compare-hud.py` cover only selected paused player controls; their baseline tolerances are not a whole-app parity claim.

## Verification and handoff

The software fallback is a bounded compatibility path, not a native shared GPU surface. Use the separate workspace's pinned toolchain for formatting, Clippy, tests and build. Run `bash tools/test-playback.sh` for generated, offline media tests; under a working graphical session run the two existing HUD tools. The [archived plan](docs/archive/PLAN.md) describes the earlier preservation checks. Record outstanding platform/device tests explicitly.

### Portable presentation milestone, 2026-12-20

Implemented physical surface sizing, decoder fallback selection, redraw on paused resize and opt-in constant-space CPU preparation telemetry. Release HUD geometry was not changed. The Linux native GPUI package built with its locked dependencies and passed format, all-target Clippy and 10 unit tests. Both opt-in real-media tests passed with libmpv: an offline 3840×2160 FFV1 frame contained the expected opaque red pixel at full dimensions; the 480×270 two-audio/one-subtitle fixture passed pause, resize down/up while paused, track switching, seek, resume, speed, volume and repeated teardown. FFV1 selected software decoding. These are libmpv-to-image checks, not a 4K monitor or display scan-out test.

This Linux environment rejects local X11/D-Bus listener creation and has no GPU device. The native window / HUD screenshots, Wayland compositor behavior, Windows/macOS hardware decoding, zero-copy presentation and HDR remain unverified. For future verification use local graphical hosts on each OS and hardware-equipped displays for decoder/scan-out measurements. Keep the existing application as the fallback.

### Release playback shortcuts, 2026-12-20

The GPUI client now implements the release's B (next audio), V (hide/show, retaining the selected subtitle or restoring the last available one) and G/H (change subtitle delay by 100 ms) commands through the shared mpv session. Audio and speed menu Up/Down wrap through the real choices instead of changing volume. Backquote opens the speed menu; F/F11 and the macOS Control+Command+F combination select fullscreen. Unrelated modified shortcuts are not consumed as playback actions. Source-specific selection memory lives only for the current playback worker. This is not a complete subtitle-style or translated settings UI.

The locked native Linux build, formatting, all-target Clippy and 11 unit tests passed. The two real-media tests passed, including visibility with the same selected track, restoring a track from Off, ±100 ms read back from libmpv, next audio, speed wrap, seek, resume, shutdown and real UHD pixels. The shipped frontend also passed its Svelte check (zero errors/warnings) and production build, and the shipping Rust workspace passed formatting. These tests are not physical keyboard, compositor or audio-output verification.

### Native verification workflow

Historical baseline: branch-scoped pushes affecting GPUI originally triggered the existing isolated three-OS verification workflow. The Linux job also compares reference and GPUI HUD captures and retains the synthetic images/anchors/report. Workflow permissions are read-only and no release is published. A triggered run is not a pass; no historical workflow is used as evidence in the present migration. The fallback shipping workspace's native all-target Clippy gate passed on Linux; its workspace tests are tracked separately.

### Offscreen visual and performance verification, 2026-12-20

- [x] Created a reproducible native GPUI offscreen player fixture at five matching 1× viewports and an independent sandboxed Chromium capture of the exact release HUD. Corrected compact text clipping and Linux tabular clock metrics rather than moving the UI to fit a screenshot.
- [x] Verified **64 measured controls across five captures**: maximum painted edge error ≤2 px and maximum center error 1 px. The fraction of pixels differing by >16/255 in any RGB channel ranged from 0.27% to 1.09%. See [all screenshots, the exact fixture and measurements](docs/gpui/player-hud/README.md). These numbers cover the paused HUD and PiP only, not whole-app parity, real window manager behavior, hover states or transitions.
- [x] Added reusable paired-image geometry, missing-anchor, per-channel color and difference-image checks. Four synthetic regression tests cover geometry, color-only changes, bad viewport/search regions and a missing thumb. Focused GPUI keystrokes verified audio/speed navigation, suppressed modified playback keys and dispatched real visibility/delay/cycle commands; the independent media fixture verified their libmpv effects.
- [x] Linux GPUI formatting, all-feature/all-target Clippy, locked build, 11 regular unit tests, both real media tests and the opt-in headless capture passed. The independent shipping workspace passed root format and Clippy, **2,024 tests (7 ignored)**, Svelte checking with **zero warnings/errors**, and the production frontend build.
- [x] Added a repeatable, isolated, multi-session full-resolution performance harness. A debug Linux software-decode run observed 112/117/114 prepared UHD frames in three six-second cycles, with first full-size frames at 273/145/203 ms. The test process peaked at 452,947,968 bytes RSS. Post-close RSS rose across these cycles; a separate five-cycle bounded-glibc-arena diagnostic retained less, without proving there is no leak. Do not equate this CPU-only debug fixture with display FPS, GPU usage or production performance.
- [ ] **Native production gate:** [GitHub Actions run 50611408228](https://github.com/kernexshadow/NuvioDesktop-rs/actions/runs/50611408228) failed on its first and second attempts before assigning a runner or executing any step on all three platforms. No workflow logs or native artifacts were produced. The local environment supports software offscreen Vulkan but denies X11/D-Bus listener creation and has no physical GPU or HDR display. No further workflow runs are requested; use local native systems. Validate real Windows/macOS/X11/Wayland window transitions and device decoding / presentation, then measure the target GPU presenter before promoting the fallback or signing off the player.

### Playback failure recovery and optimized measurements, 2026-12-20

- [x] Replaced the generic chooser-on-failure with the native release error overlay: a credential-free error, a clear Go back action, and a dimmed previous frame when available. A picker availability notice remains a chooser notice, not a playback fault. Back clears the failed standalone session. A real missing-file fixture then opened and played a valid clip.
- [x] Matched [the release error screen](docs/gpui/player-error/README.md) at 1024×576 and 640×360 before the first frame; all title, message and button edges were within 2 px. The compact Go back hover was checked as a separate rendered state: the native and release fill samples were both #fff and the bounds met the same two-pixel budget. Focused Escape and a coordinate-level GPUI mouse click both returned to the chooser. Real compositor input/animations remain unverified.
- [x] Native formatting, all-feature/all-target Clippy, locked build, 11 regular tests, all **three real libmpv media tests**, optional GPUI window-input/capture tests and strict release comparisons passed. The optional screenshot feature adds no normal Linux production dependencies: `cargo tree -e normal` matched the pre-fixture graph. The shipping workspace, fallback and its lockfile were not changed.
- [x] Ran [optimized portable performance fixtures](docs/gpui/performance/README.md), separately from compilation and fixture generation. The five 4K sessions reached their first complete frame in 64–192 ms; the process averaged 1.67 CPU cores and peaked at 524.3 MiB RSS. RSS after dropping the final receiver-held frame grew from 210.3 to 445.0 MiB across those closes. This is measured retention, not proof of a leak. Keep it open for allocator/codec profiling and longer hardware runs. Neither reported decoder used hardware on this machine.
- [ ] **Handoff:** check out the current `gpui` branch, start with this checklist and the two evidence folders, and keep the Tauri client as the shipping fallback. [The next branch CI run](https://github.com/kernexshadow/NuvioDesktop-rs/actions/runs/50613371233) also returned no runner, steps or build results. Future verification needs graphical native test machines, not a workflow run. Verify native surface import/composition, full-screen/PiP transitions, HDR/device output and repeated-playback retention on real Windows, macOS, X11 and Wayland hardware before signing off P1. The shell, onboarding and remaining screens/services have not been marked complete.


## M4 – Routes, engines, native integration and measurements (2026-12-20)

This is a working native milestone, not final certification. M3 was pushed to `gpui` at `08b7f0574f32828263efad091feee4ea9b9ca9da`. Do not conflate any earlier Tauri module or workflow status with native GPUI verification. All runs here are local; no GitHub Actions.

| Area | Implemented and exercised | Limit / next gate |
|---|---|---|
| Home, Search and Addons | Real progressively loaded provider rows, separately bounded hero sources, cancellation after leaving Home; native input/IME debounce, history, searchable catalogs, genre/filter and paging; consent-aware addon install, enable, reorder, refresh and remove. | Hero trailer currently opens a guarded official watch link on explicit action; not in-hero video. All hover, motion, source and responsive cases are not verified. [Home](docs/gpui/native-home-loading/README.md) |
| Account/startup | Original split and compact account forms, native focus and protected input, guest profile/edit/PIN/sign-out routes; scoped accounts/DB APIs. | A disposable local backend is not verification of a production account or device. See [visual evidence](docs/gpui/reference-app/README.md). |
| Details/Streams | Release-derived Details and two-column Streams. Port real backdrop, swatch, gradients, source grouping, provider-filter and refresh; published provider changes appear after Refresh. | Per-screen anchor budgets are local to the measured state; not a blanket 1–2 px or animation claim. |
| Playback | Profile-controlled autoplay with cancel/held pause and a real cross-season decode, local and guarded addon subtitle discovery/selection, styling and sync. The software renderer keeps text readable on small video viewports while retaining its size cap. Shared styling rules are usable by both frontends. | Measured for libmpv and headless Linux Vulkan only; native zero-copy import, sustained device playback, HDR, PiP/window transitions and production platform-specific limits remain open. |
| Library and calendar | Persisted library sort/layout/favorites, actual collections/transfer/history, date navigation and release notices driven by the selected profile's real stored schedule. Confirmed download deletion is limited to eligible managed files. | [Library](docs/gpui/native-library/README.md) and [Calendar](docs/gpui/native-calendar/README.md). The calendar fixture is not proof of OS notifications or production cloud pushes. |
| Media sources | Native per-profile sealed Usenet providers/explicit search; generated loopback Newznab/NNTP through the pinned sidecar produces actual media. A selected-profile media-server library routes through Details/Streams and a narrow same-origin loopback relay; real synthetic Jellyfin direct stream decoded via libmpv. | No real personal credentials, public torrents, protected media, live third-party providers, Jellyfin transcoding, HLS, Plex/Emby device or production cloud join was verified. |
| Localization, links, packaging | Native language chooser uses existing presentation dictionaries and stored preference; Dutch actually selected, redisplayed and persisted. Explicit `--open-uri` and incoming URL callbacks retain login/profile gating; an incoming link cannot silently install, join or replace active playback. Native packager scaffolding preserves fallback scheme and app identity. | Plurals/RTL/full translation, installed OS URL callback delivery, native installer/uninstaller, updates and signing still need checks. [Package scope](docs/gpui/native-packaging/README.md). |
| Performance | [Navigation timings and RSS](docs/gpui/native-performance/README.md) through real HTTP, SQLite, image decode and GPUI. Repeated playback has an independent [4K report](docs/gpui/performance/README.md). | The software Vulkan test on a build host is not native compositor timing or graphics-memory/device verification. |

**Frozen milestone validation:** formatting and locked strict all-target Clippy passed (including offscreen fixtures); all **50 normal tests passed, 9 explicitly ignored**. The separate `tools/verify-desktop.sh` run passed **18/18** real headless/loopback scenarios, including pointer+keyboard IME, auth/profile sign-out, calendar, collection editor, scoped transfer, provider paging/consent, deep links, native Dutch, Usenet editor, real media-server playback and cross-season autoplay/captions. `tools/test-playback.sh` passed **5/5** real media fixtures separately. The six [Streams anchors](docs/gpui/reference-app/streams.json) were all within 2 px; Home shelf heading right edge missed by 12 px.

**Continue, with original Tauri maintained:** real Continue Watching layouts, cached tracking and remote collection surfaces, deeper media-service/features, release-anchored responsive interaction for every remaining screen, an actual OS install/run on Windows/macOS/X11/Wayland, production display/GPU and signed-update checks. Run a fresh independent end-to-end review only when the full definition of done is ready; never infer delivery solely from compilation, screenshots or a passing unit suite.



**Full local compatibility and distribution checks (M4):** the unchanged shipping Rust workspace passed strict all-target Clippy and **2,035 tests (7 intentionally ignored)**; its Svelte frontend passed type checking with zero errors/warnings and a production build. The separate native Linux optimized executable (77,985,912 bytes, SHA-256 `a06efae978dd43189a728df75d872b7f5fb20ca8b997059dde545ba64ee6ec55`) was actually built, staged in an amd64 Debian package and executed for CLI help and the expected nonzero no-display error. See the [package audit](docs/gpui/native-packaging/README.md). No graphical desktop session, physical platform certification, install privilege, or final migration sign-off is implied.

## M5 – Native content, navigation and controlled playback

This checkpoint builds upon M4 (`2d7c5003a61164961000ac648548b9d317283618`) instead of replacing the Tauri app. The shell still uses the normal profile, repositories and native player. All testing here is local, with synthetic fixtures and no production credentials.

- [x] Continue Watching styles Card, Wide and Poster, and episode-aware Next Up from stored profile progress. Native playback targets the selected S2E1 and seeks to the existing saved offset. [Measurements](docs/gpui/native-continue-watching/README.md).
- [x] Catalog grid gets incremental provider paging with deduplication, bounded empty-page handling and retry. Opening the real metadata and returning restores scroll state. [Catalog](docs/gpui/native-catalog/README.md).
- [x] Native metadata pages for supported cast/person credits, company/network, collection and subsequent linked titles via the real Rust adapter. Synthetic known API responses exercise these routes without production TMDB credentials. [Metadata](docs/gpui/native-metadata/README.md).
- [x] Native Watch Party checks room membership and playing media, respects host-authoritative commands and reconnects followers. Two separate GPUI windows with real decoded test media verified pause, seek, resume, playback rate, disconnect, reconnection and leaving. [Scope](docs/gpui/native-watch-party/README.md).
- [x] Collection archives import/export with safeguards for unknown data and a pinned selected profile; local cloud fixtures and database tests cover ownership and malformed input. Downloads uses real managed files, groups series/seasons, confines modal focus, and deletes only a confirmed selected episode. Actual downloaded bytes played in libmpv. [Collections](docs/gpui/native-collections/README.md) · [Downloads](docs/gpui/native-downloads/README.md).
- [x] Offline selected-profile tracking caches (Trakt, Simkl, MDBList) stay separate from local watch-history progress. These tests are not live-provider synchronization.
- [x] Native Settings, Account and navigation: seven measured auth/profile poses; measured Home/Settings/Search top bar using the actual packaged DesktopNavigationBar; spatial arrows and normalized controller commands on a foreground window, keyboard focus restoration and protected-text exclusions. [Auth](docs/gpui/reference-app/auth.md) · [Topbar](docs/gpui/reference-app/topbar.md) · [Navigation](docs/gpui/native-spatial-navigation/README.md). Native OS gamepad devices are not established by normalized-command tests.
- [x] Player chapter selection uses actual libmpv chapters and seek, supports a profile-backed still-watching pause/continue gate, and stores subtitle timing per video/profile. Portable 4K CPU image ownership and process memory observations are documented separately; this is not zero-copy or HDR certification. [Player](docs/gpui/performance/README.md).
- [ ] Physical/interactive Windows, macOS and Linux X11/Wayland, GPU, HDR, PiP/focus/window-manager behavior, signed distribution, protected playback, live third-party accounts and unmatched remaining interface states are not signed off. [Windows cross-check boundaries](docs/gpui/native-platforms/README.md). A Windows type check is not a native Windows app launch, nor an installer test.
- [ ] Only run the final independent full-definition review after every outstanding required area can actually be exercised. A good test count or matched screenshots for some states does not substitute for the acceptance gate.

**Frozen M5 validation (local):** 68 native unit/functional tests passed (10 intentionally ignored); all 27 separately enabled GPUI desktop scenarios passed together (88.24 s), and all five real libmpv media fixtures passed separately. The shipping workspace passed formatting, strict all-target Clippy and 2,036 tests (seven intentionally ignored). The actual [poster preview interaction](docs/gpui/native-poster-preview/README.md) proved the 500 ms preference, visible-pointer activation, scoped SQLite save and actual title navigation; that capture alone is not a visual-parity score. Auth/Profile, Topbar, Catalog, Continue Watching and Downloads have separate reports, so their geometry or pixel results are not generalized to other pages. These results use the local offline toolchain and disposable fixture data, not GitHub Actions.

## M6 – Native series, sources, hardware input and detailed preferences

**Local milestone, not final migration acceptance.** Based on M5 `1b0f3848`. The no-argument entry still selects the native app, and the shipping Tauri app remains the fallback. No remote build service was used.

- [x] Series Details: source-derived season/episode cards, unavailable-episode handling, poster privacy blur, native input, horizontal scrolling and Back state. All 18 declared coordinates pass the 2px budget across 1024px and 720px; thresholded scoped RGB differences are 2.00% and 2.93%, not zero. [Unaltered paired captures](docs/gpui/reference-app/series.md).
- [x] Local source selection: manual default, optional first/regex preferences, cancel before any media request, reject ineligible origins, and bounded fallback after an actual 404 to a second media URL that libmpv decoded. Native display preferences and IDs remain separate from selection. [Selection](docs/gpui/native-stream-selection/README.md) · [Display](docs/gpui/native-stream-appearance/README.md).
- [x] Muted Home inline trailer uses an independent, guarded provider media session. Native poster popup looked up its actual artwork and saved only to the active profile; matched popup bounds and button size in its local coordinate frame (title/type ≤1px, four color samples ≤2 per channel). Global popup Y is still −8px. [Trailer](docs/gpui/native-home-trailer/README.md) · [Poster visual comparison](docs/gpui/native-poster-preview/release-comparison.md).
- [x] Native subtitle preferences and renderer: extra preferred language, real forced/Off and SDH handling, preserving manual choices, and an independent two-window floating-video lifecycle. Retained decoding, geometry/close and typed commands were exercised in headless Linux. A floating GPUI window is not a universal OS always-on-top guarantee. [Subtitle preferences](docs/gpui/native-subtitle-preferences/README.md).
- [x] Shared selected-profile physical controller driver extraction for supported platforms; opt-in activation, neutral/foreground gating and native pointer/key/controller integration. The ordinary shipping frontend retains its existing shared wrapper. A real gamepad and a physical compositor were not accessible. [Navigation](docs/gpui/native-spatial-navigation/README.md).
- [x] Profile-isolated History/removal/Library filters; native intentional add-on configuration, account-link waiting/cancel/expiry, localized Settings lookup, About attributions and persisted Detail Page options. [History](docs/gpui/native-library/README.md) · [Authentication](docs/gpui/reference-app/auth.md) · [Settings](docs/gpui/native-settings/README.md).
- [x] From the same isolated M6 source: 81 ordinary native tests passed (11 gated), all 35 enabled GPUI window scenarios passed together (124.51s) with real SQLite and loopback media, six actual libmpv scenarios passed, and strict native all-target Clippy passed. GPU output here is offscreen software Vulkan, not certification of a native Windows/macOS/X11/Wayland display.
- [ ] Required acceptance work remains: original screens and integrations not yet covered, dedicated signed GPUI distribution, device acceleration/HDR/native presentation, real platform runs and a fresh independent critical review once the whole definition is ready. Linux denies ordinary local compositor socket creation in this environment; see [host evidence and rerun steps](docs/gpui/native-performance/linux-compositor-gate.md). Windows cross-type-checking is not a Windows runtime test. No platform, live service or install result is inferred from another one.

**Shipping compatibility (M6):** the local Rust workspace passed formatting, strict all-target Clippy and 2,037 tests (seven gated). The only shipping-side integration change is the shared platform controller extraction; no Tauri application source was altered in this milestone.

## M7 – Native cloud files, tracking, viewport scaling and original screen controls

M7 builds on `17385bff`. All runtime evidence uses disposable Linux test data and real native GPUI/libmpv; no GitHub Actions, production accounts or external distribution were used.

- [x] Library → Cloud now reads actual authenticated TorBox/Premiumize inventory contracts with a separately approved Load, tracks connected selected-profile state and offers provider/type filters. Saved includes release-style Sort/Type, active-profile Genre/Year facets and count intersections. [Cloud](docs/gpui/native-cloud-library/README.md) · [Saved controls](docs/gpui/native-library/README.md). Arbitrary signed cloud CDN playback and destructive provider actions are not enabled.
- [x] An explicit private media-server Original File download uses the bounded, scoped transport, writes only the approved response to a managed file and can play byte-identical media after the synthetic server is shut down. [Native action and completed file](docs/gpui/native-server-download/README.md).
- [x] Details supports guarded native direct trailers without changing the title's watch progress. Trakt comments have explicit loading from the selected connection and spoiler-safe reveal, native paging, focus and dismissal. [Trailers](docs/gpui/native-details-trailer/README.md) · [Comment states](docs/gpui/reference-app/trakt-comments.md). Public YouTube remains an explicit browser action.
- [x] A signed-in profile syncs its settings, service keys, library, progress, watched history, Home layout, collections, plugin repositories and media servers by itself. Add-on synchronization is covered by local fixtures. Trakt, Simkl and MDBList sign in, keep the progress and hear what is played. [Account sync](docs/gpui/native-account-sync/README.md) · [Tracking](docs/gpui/native-tracking/README.md).
- [x] Stream groups preserve source order and variable-height controls. In the 640-result fixture only five entries were initially materialized; reaching the last result via End visited 12. The Fit/Zoom/Stretch cycle persists the original preference and was verified with actual 4:3 video and observable aspect/crop. [Viewport](docs/gpui/native-stream-viewport/README.md).
- [x] Three selected Home shelf anchors match within 1px and the popup/primary button bounds match absolutely. The seven measured Discover popup anchors match within 1px. [Raw Home evidence](docs/gpui/native-poster-preview/release-comparison.md) · [Discover](docs/gpui/reference-app/discover-menu.md). These are defined states and do not certify every animation, theme, display or viewport.
- [x] Manual update discovery is restricted to the configured dedicated GPUI distribution channel and matching OS/architecture. Controlled tests cover metadata selection and redirect refusal. The app does not download, silently install, or assert authenticity of packages.
- [x] Local strict all-target native Clippy passed. The native workspace passed 90 ordinary tests (12 gated), all 44 enabled window scenarios together (135.04s) and six actual decoder fixtures. [Navigation resource observations](docs/gpui/native-performance/README.md). These checks are independent of the shipping workspace.
- [x] Shipping workspace: formatting and all-target strict Clippy passed. One concurrent test run reported a transient Storage error in custom-server selection. The unchanged failing case passed alone, then the **entire** workspace passed with two test threads per binary: 2,039 passed, 7 explicitly gated, 0 failures. This verifies the fallback contracts, not cross-platform GPUI runtime.
- [ ] See the [domain-by-domain migration map](docs/gpui/native-coverage/README.md) for still-partial features and real platform/external-service gates. No final independent acceptance grade is claimed.

## M8 – Native local subtitle alignment, frame backpressure and scoped integrations

- [x] **CC → Align local SRT** invokes the existing local alignment service for an explicitly selected unprotected local input. A native click corrected all 60 generated subtitle cue start/end pairs to within 20 ms while preserving source bytes and manual delay; real libmpv selected the aligned track. A malformed SRT did not replace it. [Evidence, picker, MKV and audio gates](docs/gpui/native-caption-alignment/README.md).
- [x] **Portable frame delivery** keeps at most one unread image. In an isolated 3840×2160 real-decoder comparison eager delivery prepared 13 new CPU images during a deliberately unread interval versus zero in two bounded repeats. The decoder clock advanced, all sessions redrew the actual paused red/blue frame at 640×360 and released resources. This reduces wasted CPU frame work, not the cost of each displayed frame; no GPU or normal-playback FPS claim. [A/B method and results](docs/gpui/native-performance/portable-frame-delivery.md).
- [x] Native Advanced has the original single opt-in [Discord Rich Presence](docs/gpui/native-discord/README.md) switch. GPUI publishes only generic film/series state and clears when inactive, with unchanged fallback API. No real Discord client or external account was used.
- [x] Settings → Services → Integrations → Plugins shows scoped installed metadata and lets the owning profile revoke saved fallback permissions, with confirmation. [Native route, cancellations and captures](docs/gpui/native-plugin-inventory/README.md). No plugin was installed, fetched or executed; inherited records are read-only.
- [x] About → Supporters & Contributors includes an explicit [read-only account membership refresh](docs/gpui/native-membership/README.md) with no grants, billing flows or hard-coded entitlements.
- [x] Locally passed native format and strict all-target lint, **96 ordinary tests** (13 gated), **47 integrated real desktop workflows** together (170.78 s) and **7 real decoder scenarios**. No external accounts, published distribution, GitHub Actions or physical display/hardware were used.
- [x] The pinned shipping workspace passed formatting, strict all-target Clippy and the entire local test suite: **2,041 passed, 7 explicitly gated, 0 failures**. Its isolated supporter-account RPC and generic Discord IPC/idle tests both ran. The first overlapping compiler was killed; the serial lint retry completed successfully in 1m22s. No platform, account or billing inference follows from these checks.
- [ ] The [native coverage map](docs/gpui/native-coverage/README.md) remains partial. An independent final grade requires the full application and supported native hosts, not just this milestone.

## M9 – Native private Search, release Settings and real long press

- [x] Native main Search includes the selected profile’s configured private media libraries after the public addon sections, as in release SearchRepository. Debounced requests reject stale generations; a native click opens the existing private Details path. Private keys never go to public catalogs. [Scope and controlled checks](docs/gpui/native-private-search/README.md).
- [x] Player → Interface and Video expose persisted controls backed by the actual decoder and interface. The original hold gesture activates at 220 ms on the foreground video backdrop, cancels after drag, and restores the previous real rate. The targeted player fixture passed: 1.25× → held 2.5× → 1.25×, plus manual override and drag cancellation. Decoder-selection persistence passed separately. [Fixtures, hardware exclusions and evidence](docs/gpui/native-playback-interface/README.md).
- [x] Wide Settings uses the release navigation categories, selected indicators and focus behavior; narrow Settings remains a single list. On captured release/native pairs the selected Watch box and sidebar divider coincide, the rows/search controls differ by at most 1 px, and the two heading ink bounds remain up to 5 px apart. [Raw pairs and scoped pixel differences](docs/gpui/reference-app/settings-navigation.md).
- [x] The isolated private Search service and window click-through passed. The first combined run exposed two virtual-clock/window-activation mismatches in the tests; both now pass against real GPUI input, with actual libmpv for the hold. Native strict lint, 97 ordinary tests (13 gated), and seven decoder scenarios passed.
- [x] Final serial native fixture run **50/50 passed together** (137.22s). A previous run overlapping heavy builds was killed; the serial invocation completed in 140.52s with maximum child RSS 1,698,156 KiB across the entire multi-window test process. This is not a single-window memory, leak or compositor claim. The shipping-root build/test source is byte-identical to M8, whose full 2,041 tests passed (7 gated); the shipping formatter was rechecked.
- [x] An optimized native Linux amd64 executable (89,262,904 bytes) and local Debian package (19,436,940 bytes) were built, extracted, and smoke-checked for byte identity, desktop metadata, isolated help and no-display rejection. [Hashes, dependencies and verification limits](docs/gpui/native-packaging/m9-linux-package.json). No real display, Windows/macOS binary, installer execution or hardware validation is claimed.

## M10 verified migration slice — native controls and fresh acceptance evidence (2026-12-21)

Baseline: `a823e4d8e70b555d54eefa70421052378cd632e6`; this section is not a
final acceptance grade. Continue from verified source rather than assuming that a
previous build cache, screenshots or unpublished changes survive a host reset.

- [x] Re-established the standalone 1.100.1 Rust toolchain, Linux software
  Vulkan/libmpv prerequisites and pinned 1.99.1 fallback toolchain locally.
  [Architecture gate](docs/gpui/native-architecture/README.md): all 14 shared
  manifests are free of GPUI dependencies and the native Linux, Windows GNU and
  ARM64 macOS graphs contain GPUI without Tauri/WebView; these are not runtime tests.
- [x] Regenerated the original 0.1.44-beta typed Search capture byte-for-byte;
  [typed Search](docs/gpui/reference-app/search-results.md) and
  [profile picker motion](docs/gpui/reference-app/profile-mesh.md) separate original
  images from native evidence. Never reuse an archived frame as fresh test output.
- [x] Verified the editable Home shelf name, separately painted personal movie rating,
  Dutch Details/Streams controls, profile motion, no-argument startup/failure, party
  host/follower handoff, IntroDB skip and Continue Watching actions on real native test windows.
  A scoped review found two identity bugs: Mark as watched swapped content ID/type,
  and a movie with an embedded video could be mislabeled as an episode in Watch Party.
  Reused the canonical watched mapper and normalized movie identity. Real GPUI clicks now
  persist the intended S2E1 only; two native clients accept series→movie transitions
  without exposing private IDs. Both focused workflows passed, then the complete suite reran.
- [x] [Six-state visual gate](docs/gpui/native-visual-regressions/README.md): 35 declared
  original-vs-fresh boxes passed. Two Settings heading ink boxes were 5 px off; this is not
  blanket pixel parity. Typed Search, profile hover motion and Continue Watching action
  comparisons have their own bounds/raw frames.
- [x] Recorded twelve actual open/decode/close resource samples and a second quiescence
  experiment. All sampled frame owners released, but anonymous memory/RSS increased;
  the cause is not resolved. [Observed measurements](docs/gpui/native-performance/repeated-playback.md).
- [x] Separate GPUI workspace formatting, strict all-target/all-feature Clippy, 105 ordinary
  tests (13 gated), the fixture-enabled regular run (107 passed), 57 native window workflows
  together (129.07 s), seven libmpv media fixtures, and the Linux development link passed.
  The pinned Usenet sidecar also completed loopback Newznab/NZB/NNTP replay. No production
  provider contacts, native Windows/macOS launch or physical GPU behavior is implied.
- [x] Staged and verified the locally built Linux development ELF in an amd64 Debian package
  (30,015,540 bytes, SHA-256 `3762b73966fe112fe01c3a9de05c664085841534259c3b8de2345ca565c1dcdf`).
  Extraction, byte identity, desktop metadata and actual isolated `--help`/no-argument
  no-display exit (1 with no data files created) passed. This is not a signed release build.
- [ ] Physical native Windows/macOS/GPU-HDR and X11/Wayland/installation, applicable
  provider/account integration gaps, and remaining feature coverage still prevent
  the final independent full-definition review.

The full fallback run also exposed a timing-dependent assertion in the existing two-client
Watch Party fixture. It sampled a moving remote clock once for its expected seek and
again separately while executing the four synthetic drift checks. Reusing the same
remote timeline instant for those cases keeps the exact position assertion and local
monotonic debounce steps intact. No production playback tolerance was changed.

**M10 fallback compatibility verification:** the shipping Svelte app passed type checks with no errors or warnings and its production build. With Rust 1.99.1 the root workspace passed formatting, strict all-target Clippy and 2,041 tests (7 gated). All 561 baseline files under `apps/desktop/` were compared by byte hash and mode and were unchanged. The two changed shared crates alone also passed 492 tests. Final corrected GPUI source again type-checked for Windows GNU locally; no Windows executable or runtime is implied. These are local results, not GitHub Actions or final migration acceptance.

## M11 — native startup, catalog recovery, app settings and playback handoffs

- [x] The **post-intro** launch wait uses the original wordmark/indicator arrangement; the
  completed host opens immediately. Four genuine release/native captures at two viewport
  widths and three animation times place all measured edges within 2 px; scoped RGB outliers
  are 0.13–0.27%. Native reduced motion has a stationary arc. This does not implement the
  separate, conditionally shown initial launch animation; do not infer it from this fixture.
- [x] Home distinguishes absent catalogs, empty data and failure; native Retry through a
  recovering local catalog leads to the correct hero and Details. An empty Home remains
  keyboard-navigable: real Tab/Enter through Settings search opens Addons and edits its
  native textbox. Search distinguishes no sources/no matches/failure with genuine retry
  and translated copy. The no-match capture passes all geometry anchors (3.14% scoped
  changed pixels). [Raw comparison scope](docs/gpui/native-m11-reference/SEARCH-STARTUP.md).
- [x] Playback Settings exposes the released nine-row order. All rows navigate to real
  controls; Video decoder persistence is exercised. The card and active Media rail match,
  but not all glyphs or descriptions: scoped changed pixels fell from 12.18% to 4.26%.
  [Measured deviations](docs/gpui/native-m11-reference/PLAYBACK-MEASUREMENT.md).
- [x] Same-video source replacement preserves a paused player's time, paused state and
  saved subtitle offset; the real libmpv clock advances only after explicit Play. An
  opened public party invite requests a room preview only after the session is ready;
  Join remains explicit, exit cancels preview, and an existing room isn't replaced.
- [x] Account's confirmed download adds **missing** public playback-progress entries
  without uploading, overwriting local progress, importing provider tokens or crossing
  profiles. Genuine Settings click, cancel, account mismatch, exact authenticated loopback
  payload and sibling isolation were tested using a synthetic session, not a live login.
  Explicit Details Save/Remove add-on events require a separately checked installation
  in the same unlocked profile; suite covers precise public-ID payload, revocation and
  suppression of inherited/unknown sessions. No unapproved plugin execution or live calls.
- [x] Isolated GPUI validation: formatting, strict all-target/all-feature Clippy, 109
  ordinary tests, 111 fixture-enabled regular tests, seven libmpv fixtures and **62 native
  workflows together** (148.27 s). An initial 61/62 run exposed a keyboard fixture tied
  to a superseded Home shortcut; the final run uses the real accessible Settings path.
  Both release comparison matrices ran against frames generated by that final suite;
  nine analyzer unit tests passed. Windows GNU type-check passed (33.05 s), not a Windows
  startup or release link. The actual Linux development ELF was linked and verified in a
  disposable amd64 package, 30,129,576 bytes (SHA-256
  `2ba152795a800f86adb4c1d44e116c37f3543cd87de24291a85d46f88a0da699`). The extracted
  executable passed CLI and honest no-display behavior, not a host compositor launch.
- [x] Matched 12-session lifetime controls returned sampled image owners, thread counts
  and descriptors to baseline but showed substantial RSS growth even with no window.
  This is evidence against attributing all growth to the window; no root cause or general
  leak fix is claimed. [Four raw runs](docs/gpui/native-performance/window-vs-control-playback.md).
- [ ] Follow the [route coverage inventory](docs/gpui/native-m11-reference/coverage.md).
  Conditional initial splash, remaining account/provider/plugin features and modes,
  unresolved layout states, real native hardware/OS execution and signed distributions
  are not signed off. Preserve the final independent full-definition review gate.


**M11 checked in the canonical checkout.** The Linux GPUI app passed both ordinary suites
(109 without fixture features; 111 with them), all 62 real offscreen workflows together
(137.45 s), both release-state layout gates, and seven real libmpv media fixtures.
The native application formatted, passed strict all-target/all-feature Clippy and linked.
The unchanged Tauri frontend checked with no warnings or errors and built; root formatting,
strict workspace Clippy and 2,042 tests passed (7 explicitly gated). A synthetic
account test also verified that rejected progress downloads added no RPCs beyond login and
that successful and oversized read requests added exactly two; no live account was used.
[Fresh M10 layout report](docs/gpui/native-m11-reference/full-m10-matrix.json) ·
[Fresh M11 layout report with explicit non-matching ink](docs/gpui/native-m11-reference/full-visual-matrix.json).
The canonical, development-mode amd64 package was 30,113,248 bytes,
SHA-256 `fe4a8437238b0b8f83f086f284e018e4fbd516f40f8496f26cad258bb2334422`; its extracted executable passed the CLI and no-display smoke test.
This is a local development milestone, not a signed production distribution, real Windows/
macOS launch, hardware acceleration certificate or final migration grade.


## M12 — Profile editing, interrupted downloads, room administration, Calendar and native browsing

- A local profile can edit its existing name and palette, return through Account and re-open with the same identity. Registered profiles retain their cloud flow. Installed plugin removal requires the owning profile and an unchanged repository snapshot: cancel is non-mutating; confirmation removes only the reviewed entry and associated saved permissions, not sibling repositories. This does not execute or install plugin code.
- Interrupted owned Downloads have a scoped, confirmed cleanup path and an explicit **Choose fresh source** action. A user selects an actual source; a new request starts at byte zero in a separate file. Old partial bytes remain intact until separately removed. The picker binds to the same selected database handle, profile and exact saved row. Ambiguous new episode IDs, stale rows, foreign profiles and same-number profiles in another database are refused. No signed request URL/headers are stored for retry. [Verified behavior and limitations](docs/gpui/native-downloads/README.md).
- Local Usenet Sorting uses the shared ranker. Priorities move and reverse, a real ranked preview updates, Discard preserves the saved configuration, and Save is atomic to the unlocked profile. Profile store tests use a synthetic protected SQLite fixture; locked real stores cannot be silently edited. Sorting does not contact an indexer or server. The larger Usenet services, diagnostics and stats are separate areas.
- Watch Party hosts can remove a specific current member after confirmation. The action rechecks host, room and target in the shared repository, and the synthetic two-window run exercised actual cancellation, removal and removed-client closure. No production rooms, credentials or other accounts were contacted.
- The Calendar uses native full-window month and agenda layouts, a selected-day pane, working mode changes/Back and a genuine episode in the selected day. At two release viewports, all **37** declared element boxes measured within 2 px per edge (16 exact). A strict gate uses unedited pictures and retains regional RGB differences; text still differs. The pinned release disables its desktop Notifications destination; the separate in-app alerts are not presented as an original screen. [Reference, native frames and measurements](docs/gpui/native-calendar/README.md).
- Settings Back remains an actual accessible action with its 36 px hit target. Its bright arrow now falls within 2 px; the full visible arrow bounds match in the sampled Playback state. The first M12 run failed the Back regression despite all 68 functional workflows passing: the native shaft was six bright pixels wider. The new gate no longer allows the old Back discrepancy. [Actual original/native metrics](docs/gpui/native-settings-back/README.md).
- Home's progressive feed, hero read model, fresh search result shelf, tile header actions and full Catalog route/cache now share immutable catalog snapshots. Full catalog payloads are no longer duplicated per header or every render; a successful pagination result forks on the background path, not on the UI thread, and reuses the result for navigation and restoration. Real route tests exercise pointer identity, pagination/return, hero deduplication and cancellation. This is a structural optimization; no end-to-end speedup is inferred.
- Matched direct libmpv, no-window, and offscreen-window diagnostics ran for 12 and 60 cycles each. All 216 closes restored sampled thread/fd baselines and released sampled ownership. RSS rose in direct libmpv as well as native GPUI, then tapered over cycles 36–60, not a proof of either a heap leak or a fixed plateau. No speculative frame-hint change was adopted: paired real paused subtitle/resize output agreed, but ordinary playback and a natural pause showed no idle draws to remove in the observed workload. [Raw compact data and reproducible diagnostics](docs/gpui/native-performance/m12-playback-lifetimes.md).
- **Open:** the above are particular native flows, visual states and synthetic provider contracts. Remaining native provider/plugin and account workflows, unmatched screens/animation/interaction states, linked and actually launched Windows/macOS artifacts, hardware decode, HDR, compositor-level presentation, signed distribution and full independent review remain outstanding. No GitHub Actions were used.

**Exact M12 verification:** all **68/68** native Linux workflows passed together in 157.24 s, including the first 68 originally retried against the corrected Back measurement; the earlier run was a functional pass but a visual failure. The [three full-run reports and four native functional captures](docs/gpui/native-m12-evidence/README.md) distinguish those claims. The final separate workspace passed formatting, strict Clippy, 114 ordinary tests (116 with fixture features), seven actual libmpv media fixtures, and a real Linux link. The unchanged shipping Tauri UI passed type checking with zero errors/warnings and a production build; all 561 tracked UI/Tauri files were checked against the baseline. Its Rust workspace passed strict formatting/Clippy and 2,042 tests (7 gated). The package smoke extracted and executed the exact development amd64 ELF, checked desktop metadata and verified clean nonzero startup without a display; the local .deb was 30,320,128 bytes (SHA-256 `9c9e89638c70b3b36624d570f7bc28b90bf4f23e3df02c735189f4d8ddca77ff`). No signed installer or host-compositor startup is implied. The corrected Windows GNU sources passed a local offline type check; this is not a linked .exe or a Windows run.

## M13 — Continue Watching input, RTL Settings, Cloud filter and private media

**Verified local milestone, not complete migration acceptance.** Based on M12 `c249c379e1c320496a16b6dddce32db809902f9e`. [Seven raw native captures, original references and four full-suite visual reports](docs/gpui/native-m13-integration/README.md).

- [x] Actual 499→500 ms primary hold lifts the displayed poster. Movement/early release cancels, held release does not play, and keyboard focus + Shift+F10 presents the original sheet fallback. Fixed missing lifted progress and grip, duplicated artwork and mismatched Remove style. Both settled original states have all 26 declared geometric checks ≤2 px; raw >16/channel ROI remains 2.543% sheet and 4.735% zoom. Native onset is an independent origin check, not fabricated reference animation timing.
- [x] Read-only scoped Cloud Library file-name filtering and transfer progress; no extra provider requests for typing/selection, and no new cloud playback claim. Saved Plex and Emby Browse→Details→Streams→decoded media→Back proven with independent synthetic servers and actual libmpv. Reject stale or substituted edition before media reads. No production service login, DRM, transcoding or peer content.
- [x] Real Arabic selection and wide Settings layout/focus direction. Test distinguishes identical Arabic labels by control identity. Broader RTL remains open. Bundle translations from the runtime worktree; the same built helper generated the distinct expected tables for two synthetic worktrees and refused a missing English key.
- [x] All **71/71** isolated real native window workflows together (183.98 s), four strict original-vs-native regression reports, 115 ordinary tests / 117 with fixture support, seven genuine libmpv media fixtures, formatting, strict all-target/all-feature Clippy and a Linux link. Shipping UI produced 0 errors/warnings and a production build; all 561 UI/Tauri files verified byte/mode-identical. Root pinned workspace strict lint and **2,042 tests passed, seven gated**. No GitHub Actions.
- [x] The Linux development .deb was 30,353,840 bytes (SHA-256 `5aa8f069d7b582426fb1e80df5f6a25d73a5e15b150f26af09aa8f31c3d61c93`); the exact extracted input binary, desktop entries, CLI and expected clean no-display error were verified. Windows GNU type-check passed locally. The [offline trusted Windows shader export](apps/desktop-gpui/tools/package-native/windows-shaders/README.md) has six portable synthetic checks, not a real Windows-produced bundle. No Windows .exe, Windows/macOS runtime, hardware GPU/HDR, native compositor or signed installer is established.
- [ ] Next: complete authentic Collection editor save/discard and folder modes, scoped metadata folder pages, episode/season Watched controls and sheets, private room overlay and outstanding subtitle controls, then remaining gap audit. Continue through missing features and independent final acceptance, not merely a prototype or a test count.

## M14 — Collections, real Episode decisions, Watch Party dock and subtitle styling

**Verified local milestone, not final acceptance.** Parent: M13 `d4b5a83e618766b6e3a147025a1d1ba5e4a6963b`. [Raw frames, original captures and all nine geometry reports](docs/gpui/native-m14-integration/README.md).

- [x] Actual Collection root/folder editor with local nested drafts, original persistent/new captions, real Save/Back and atomic selected-profile conflict detection. Tabs/Rows/All configurations survive reload. Clicking an authentic stored TMDB folder source uses the existing configured client's key/language in the bound profile, supports Load more and refuses retired/disabled state. No new automatic Home fetch or live service used.
- [x] Episode-card Watched sheet, current/previous/season decisions and identity-checked atomic local progress changes with future, duplicate/stale, sibling and profile guards. Four actual GPUI Episode states plus four Collection states passed their scoped release geometry checks: 53 and 44 bounds respectively, within 2 px per edge. All 11 packaged release originals (including the three separate Season-only states) were reproduced byte-for-byte by the combined, offline harness. This is not a native Season-chip or whole-screen parity claim.
- [x] Active Watch Party player pill opens a right-hand roster without rejoining or changing playback. Real two-client loopback playback and pointer/keyboard opening/dismissal; no live room. Profile plain-caption size, bold and vertical offset were applied by libmpv to genuine generated media; styled ASS is not rewritten.
- [x] 74/74 real native window workflows together in 179.96 s. Linux: format, strict Clippy, 119 regular tests / 121 with offscreen support, eight actual decoder fixtures, complete build. Shipping UI/Tauri's 561 source files unchanged, Svelte diagnostics clean, production UI build, root strict lint and 2,042 tests passed (7 gated). Local Windows GNU **type check only**, no executable or native launch. No GitHub Actions used.
- [x] 30,573,400-byte Linux development .deb, SHA-256 `7571999c639339ca8750f22cebefe4bb043854820892fcfa35b289ecd419e60d`. Exact extracted ELF SHA-256 `8d5633bc89aeac29c6e627e80f106c88068ee01aca6afb99373e80459f241ba4`; desktop metadata, isolation, help and expected no-display failure verified. The offscreen native tests are not physical X11/Wayland, GPU/HDR, Windows/macOS runtime or signed installer certification.
- [ ] Next: independent Season-chip actions and previous seasons, authentic Home hero-source selection, scoped Cloud file playback and Usenet statistics; continue all remaining Settings, player, platform, integration and measured parity work. Final independent review has not occurred.

## M15 — Home Layout, Season menus, Cloud playback and measured Usenet

**Verified on isolated Linux, not a finished cross-platform release.** Parent: M14 `6f4a0d8d3499be7a73044675c3f6e56ff5bbf7d8`. [Raw native frames and all 13 full-run visual reports](docs/gpui/native-m15-integration/README.md).

- [x] Actual two-source Home hero picker and real persisted Home background modes in release order. Cleared sources do not reappear after restart; hidden shelves can still supply an explicitly selected hero. Selected profile artwork and switches visibly change Home. Both actual viewport sizes and four interaction states passed **94/94 original geometric anchors** after measuring and correcting 13→33→46→94. Raw region RGB deltas above 16 remain 2.211–4.183%; not whole-image parity. All ten pinned original frames and both original persisted-state receipts reproduced exactly.
- [x] Season-chip context/keyboard sheet, previous-seasons mark-only behavior, current-season toggle, retained episode rail and focus on return. Four Episode plus three Season states meet **77/77** original bounds within 2 px. Real atomic per-profile watched actions protect future and unrelated episodes.
- [x] Selected supported Cloud file → owned anonymous loopback relay → advancing real libmpv, then Back to the same filtered inventory; limited provider and media constraints are explicit. Real Usenet source events feed scoped Stats and Diagnostics: filter, confirmed reset and generated local sidecar transfer including first-frame measurement. No public media, production login or live provider/room used.
- [x] All **79/79 native window workflows together** (186.38 s), 122 ordinary native tests / 124 with fixture support, 8 actual decoder fixtures, separate measured real sidecar test, strict format/lint and Linux build. The shipping Svelte UI check/build and strict root Clippy passed; all 561 shipping app sources retained their baseline content/mode. Full shipping workspace rerun: **2,044 passed, seven gated**. One earlier full run returned a transient Storage error in an unchanged synthetic account-reopen test; five exact repeats, all 85 sync tests and the whole workspace then passed without changing the test. The original cause is not established.
- [x] The Linux development package was 30,799,944 bytes (SHA-256 `a9b460943c18b62538068e0b8b165dc42484dfb1b81452d65eebecc689d0dce9`); the exact extracted ELF `396aceda826c450e5d209521813e0d319ede80f7f0b0dbeaa168773921c463b9`, metadata, isolation, help and clean no-display failure passed. Exact Windows GNU source check passed, not a linked .exe or Windows runtime. No GitHub Actions.
- [ ] Next: actual addon confirmation, native playback track/caption controls and diagnostics, Collection View All, per-profile visual options, room chat and safe plugin preview. Complete remaining domains and certify real desktop hosts before independent acceptance; no final grade is claimed.

## Native application milestone 16: scoped surfaces and media observations

Intermediate verified milestone on `gpui`, after M15 `23c9a5d7c15c156418b7fd3dd4943608ff96743c`. [Renders, initial/final measurements and test details](docs/gpui/native-m16-integration/README.md).

- [x] Actual original Addons Yes/No action, session-bound conditional mutation, No/Escape and keyboard behavior. All five measured original boxes within 1 px, dim/restoration verified; raw ROI RGB>16 3.177%. All three official packaged originals reproduced exactly, not reconstructed.
- [x] Rows Folder → View All with exact selected source/genre pagination and return; profile poster artwork/badges; explicit metadata-only plugin preview; actual room chat read/acknowledgment from a two-client player dock. No real network provider, plugin execution or auto-registration.
- [x] Local subtitle cue selection sets actual libmpv delay while paused; stale selection rejected. Real software-decoder technical information for 480×270 and 3840×2160; display HDR remains unverified. Windows portable dependency checker expanded and tested without claiming a Windows build or installer run.
- [x] Local Linux: strict fmt/Clippy, 125 ordinary/127 fixture-enabled ordinary tests, all 83 GPUI scenarios together, nine actual decoder tests, and controlled Usenet sidecar fixture. Linux development package built/extracted/checked. Shipping UI/561 fallback files unchanged, strict lint and 2,044 workspace tests passed (7 gated); initial missing diagnostic on unchanged test is documented.
- [ ] Next: verify no-argument window placement/restore, true app process performance, re-opened embedded audio/subtitle selections and preferred languages, and room dock composition. Continue original-vs-native comparisons, remaining application features and host-specific verification; independent whole-app final review has **not** begun.

## Native application milestone 17: window lifecycle, remembered tracks and room chat

Intermediate after M16 `63085abc5eae1b6c85e461b547f93e21791f2510`. [Measured startup, app navigation, playback lifetime observations and native captures](docs/gpui/native-m17-integration/README.md).

- [x] Actual no-argument window placement, bounded monitor-aware restore and background save with latest eligible geometry across normal close and immediate reopen. Playback fullscreen/PiP are excluded. Headless explicitly tests a previously floating state; test-platform maximize, actual display and direct-quit durability are not claimed.
- [x] Explicit per-title/profile embedded audio, subtitles and Off survive source replacement and reopen without guessing positional IDs. Preferred-language filtering applies to actual embedded choices while retaining Off/Unknown/active. Native player dock chat composer sends only on explicit action and does not trigger transport keys while typing.
- [x] 86 native journeys, 129/135 ordinary and offscreen-enabled tests, nine actual libmpv fixtures and the local sidecar transfer; complete shipping suite 2,045 passed (7 gated). Scoped correction to an existing sidecar test removes a transient mutex assumption, not its stopped-state assertions. Development Linux package checked, Windows GNU type-check only. Six fresh/seeded synthetic process startup/navigation measurements, 180 navigation cycles, separate playback-lifetime sampling; not hardware acceptance.
- [ ] Next: authentic track selectors and Person route including biography and typed credits, one-shot interrupted-playback launch prompt, original informational guide/skip controls and optional sidecar packaging. Remaining integrations, native host gates, visual states and independent final acceptance are open.
