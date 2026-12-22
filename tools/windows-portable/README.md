# Future reviewed portable Windows x64 build (not yet run)

No Actions invocation, distribution, runtime download or release took place when
writing this tooling. This is a staged release gate, not a downloadable portable release. Previous native Windows hosted decode 9/9 with official
UCRT64 mpv 0.42.0-2 (job 157571648979) proves compatibility with that installed
runtime in the prior test, not portable release playback. The 147 packages
printed in that installation transaction include dependencies/tooling, not
the required DLL closure. Do not copy all of them.

## Minimum single future Windows-2022 runner, explicitly authorized before use

Use a fresh disposable interactive GitHub-hosted Windows x64 runner in
haaihond/nuvio-gpui only. No installation to default C:\msys64\ucrt64\bin,
no removal or cleanup of any global installation.

1. Produce the ordinary locked, native MSVC release executable and record actual
   SHA256 from this run. Preserve authentic D3D11 SDK shader assembly.
2. Assert default libmpv-2.dll and mpv-2.dll absent. Existing global runtime
   makes the runner unsuitable, not permission to remove it. Select a fresh,
   short, private ASCII, non-redirected runner-temp path for a separate MSYS2
   installation, never a shared prefix.
3. Use a versioned official x86_64 MSYS2 base archive from
   https://www.msys2.org/docs/installer/. Verify published SHA256 and detached
   signature against its officially documented primary developer fingerprint
   0EBF 782C 5D53 F7E5 FB02 A667 46BD 761F 7A49 B0EC. Verify the pinned identity;
   never skip verification or retrieve an unverified key. Inspect archive path
   safety; extract within explicit private prefix only; run its own trusted
   login shell once. MSYS2 documents this as equivalent to installing without
   Windows integration. Its own pacman -Suy must fully update the isolated
   installation; close/restart only that prefix's terminals if prompted.
   Require official repo package signatures; install
   mingw-w64-ucrt-x86_64-mpv only there; do not install test encoders into the runtime prefix or ship them. The deterministic raw AVI fixture needs no recording software.
   Version 0.42.0-2 is the prior compatibility evidence, not a guarantee of
   availability in rolling repositories. Actual package versions and signed
   archive hashes must ultimately match reviewed inventory. If pacman did not
   retain the exact detached signatures, obtain exact official matching
   signature files only under the future runner's approval, then verify using
   installed trusted keyring. Never substitute newer builds or weaken signature
   trust. The Python pipeline itself never downloads anything.
4. Use the existing reviewed native no-console inspector source to compile an
   exact x64 no-console.exe into RUNNER_TEMP and record its SHA256. The builder
   generates the independent raw BI_RGB BGR24 AVI entirely locally from fixed
   code (160x90, 6fps, 60s, opposite red/blue halves swap each second). Pinned
   fixture SHA256 e6c8aabaaed5e044185adf9013e5876b65c063a5da6bd2a8472c0f6a4138701e.
   Installed system FFmpeg verified the exact raw AVI locally as separate generator evidence. A second mandatory H.264/AAC MP4 fixture must be generated and independently decoded with explicitly reviewed, hash-pinned test-only ffmpeg and ffprobe from an entirely separate disposable test prefix. Neither tools nor their DLLs or provenance archives are distributed.
5. Put these scripts under tools/windows-portable/:
   portable_pipeline.py, audit.py, prepare_runtime.py, codec_fixture.py,
   verify-portable-windows.ps1.
   Run test_portable.py, test_prepare_runtime.py and test_codec_fixture.py before hosted stage. Inventory invocation, in one
   PowerShell command (substitute exact verified same-run paths and hashes):

       python -B tools/windows-portable/portable_pipeline.py --isolated-msys-root "$isolated" --binary "$builtExe" --binary-sha256 "$exeSHA" --package-script "$env:GITHUB_WORKSPACE/apps/desktop-gpui/tools/package-native/package.py" --package-script-sha256 "$reviewedPackageScriptSHA"

   Output is diagnostic-only inventory: exact static PE/delay import closure
   from app + libmpv, versions, package signed archive SHA, exact installed DLL
   SHA, notice-file candidates. Any legitimate known runtime-loaded DLL root
   must be added explicitly as a repeated --dynamic-root exact-basename.dll,
   then redo inventory/provenance for recursive imports. No copying arbitrary
   bin/*, PATH search, or inbox modules. Any missing, ambiguous, wrong-architecture,
   non-package-owned, untrusted or changed runtime file blocks the pipeline.

## One explicit operator review bound to exact inputs

An identified reviewer independently verifies redistribution and corresponding source
for each exact proposed package, not package count/license labels. MSYS2
license descriptions are best-effort (https://www.msys2.org/license/) and notice
files may be absent. For each exact owner/version/archive digest, inspect pinned
official MINGW-packages recipe commit and build flags, obtain matching official
source tarball plus all omitted upstream source tarballs, patches, build scripts
and notices needed for genuinely complete corresponding source. A source-only
tarball does not by its name prove source completeness. Review dynamically
loaded modules, runtime-loaded codecs/plugins/package data for intended shipped
features; if non-DLL runtime files are required, this narrow pipeline blocks
until explicit safe support exists. Review other licenses, including applicable
Windows runtime terms. Include complete RuntimeNotices and project GPL text.
Private hosting is not a blanket exemption for conveying licensed software.
See https://github.com/mpv-player/mpv/blob/master/Copyright and
https://www.msys2.org/dev/package-licensing/.

Operator supplies separately approved JSON manifest with an exact SHA256. Use
actual inventory from step 5 verbatim. Manifest structure (not valid approval
until all placeholders are replaced with actual independently reviewed inputs):

    review: {
      approved:true, reviewer:<actual reviewer>, scope:"private-development-recipients",
      corresponding_source_complete:true, notices_complete:true,
      native_dependency_closure_reviewed:true, runtime_loaded_components_reviewed:true,
      redistribution_terms_reviewed:true, non_dll_runtime_required:false
    }
    inventory: <exact returned inventory object>
    package_sources: [for EVERY exact package: {
      package, version, binary_archive_sha256,
      source_url:<exact official MSYS2 versioned .src.tar.zst URL>,
      source_file:<basename in separately prepared private source dir>, source_sha256,
      recipe_url:<official MINGW-packages/blob/40-character-commit/.../PKGBUILD>,
      recipe_file:<basename>, recipe_sha256,
      source_matches_binary_reviewed:true, license_and_build_flags_reviewed:true,
      source_components_complete_reviewed:true,
      supplemental_sources: [each additional reviewed versioned upstream URL/file/hash: {
        url,file,sha256,official_versioned_origin_reviewed:true
      }]
    }]
    project_source: {
      git_commit:<exact GITHUB_SHA>, file:<tracked-only source archive basename>,
      sha256, matches_executable_reviewed:true
    }
    project_license_sha256: <actual repository LICENSE>
    notices: {file:<complete combined RuntimeNotices basename>,sha256}
    probe_sha256: <approved exact PowerShell source digest>
    fixture_sha256: <fixed generated AVI digest above>
    prepare_runtime_sha256: <approved exact extraction/AVI helper digest>
    console_inspector_sha256: <actual reviewed same-run native inspector digest>
    codec_fixture_sha256: <exact integrated deterministic generator source digest>
    compressed_fixture_sha256: <optional independently known same-toolchain H.264/AAC MP4 SHA; omit if unknown>
    test_codec_tools: {
      approved:true, test_only_not_redistributed:true,
      native_dependency_closure_reviewed:true, runtime_loaded_components_reviewed:true,
      isolated_prefix_reviewed:true,
      source_archives: [for EVERY exact authenticated test-only source archive: {
        file:<basename in separate private codec-provenance directory>,
        url:<exact official versioned URL>, sha256,
        official_versioned_origin_reviewed:true, authenticated_origin_reviewed:true
      }],
      files: [for EVERY exact direct test-tool file, including both EXEs and any DLLs: {
        name:<lowercase basename>,sha256,source_archive_sha256,
        matches_authenticated_archive_reviewed:true
      }],
      dynamic_roots: [every explicitly reviewed additional runtime-loaded test-tool DLL basename]
    }

Test-only ffmpeg.exe/ffprobe.exe and their exact PE normal/delay/dynamic DLL closure must
be in a dedicated nonredirected RUNNER_TEMP prefix, disjoint from the shipped runtime,
corresponding-source directory and separate private codec-provenance directory. An
identified reviewer verifies authenticated/versioned origin and exact bytes from the
approved test-only archive(s); pins and archive SHA are machine-checked, no network,
PATH search, extra DLL, or automatic substitution. Do not copy any of those files into
the candidate ZIPs. The approved hash-pinned generator must encode the exact independently
generated raw AVI twice, separately, with fixed flags and stripped metadata. Both encodes
must pass actual independent format, frame and PCM decoding checks: 60s MP4 H.264 yuv420p
160x90 at 6fps, AAC stereo 48 kHz; six alternating decoded RGB frames including the end,
four non-silent distinct stereo PCM windows. Both actual output SHAs and numeric decode
reports must match exactly. If a previously independently known same-toolchain MP4 SHA
is supplied, both must match it too; omit the optional field otherwise. Bind the observed
SHA and evidence before app staging or ZIP creation, record the two-encode count and
optional prior pin, and use that bound SHA before, during and after native replay.
The local Linux FFmpeg hash is NOT a valid Windows tool or prior movie pin. Any changed
reviewed tool, source or shipped file remains a hard failure; no test-media fallback weakens
their pins. No assertion of audio device sound output.

Explicit verified inputs only in private runner-temp directory. No source link
fetching, credentials, or asset transfer by the pipeline. Reviewer approves exact
manifest SHA. If runner expires or any package/archive/source bytes change,
redo inventory review and exact restoration; no drift. A single runner is
practical only if this review and source preparation fit its explicitly
approved time/billing window. Otherwise split inventory-review and clean
replay with second authorized native runner (additional package/probe and build
time), never bypassing review or removing global software.

## Verified portable assembly

Invoke the same inventory parameters (including exact dynamic roots), adding:

    --review "$reviewJson" --review-sha256 "$explicitlyApprovedSHA" --source-dir "$privateSourceDir" --probe "$env:GITHUB_WORKSPACE/tools/windows-portable/verify-portable-windows.ps1" --console-inspector "$env:RUNNER_TEMP/no-console.exe" --codec-tool-prefix "$approvedSeparateCodecPrefix" --codec-provenance-dir "$privateCodecArchiveDir" --scope core-only --output "$env:RUNNER_TEMP/nuvio-portable-core-only-reviewed"

Builder first generates the verified raw AVI and H.264/AAC MP4 under private scratch,
checks the fixed raw AVI SHA and the two independently generated and decoded MP4 SHAs
with the separate vetted test tools, binds the observed MP4 digest before packaging, then stages only exact audited files in a fresh private directory, creates
both candidate ZIPs inside a disposable temporary directory, validates both by
exact entry/hash, extracts the actual app ZIP into a new private test folder,
checks every allowed filename (exe, exact audited DLLs and four specific docs:
LICENSE.txt, RuntimeNotices.txt, runtime-files.json,
SOURCE-AND-RUNTIME-MANIFEST.json), complete inventory hashes, x64 executable and
DLL PE signatures and dependency closure. Only then invokes the bound
PowerShell probe on the exact extracted ZIP files through exact native
PowerShell 7 without execution-policy bypass. Probe requires disposable interactive Windows, fresh app profile before
first launch, same verified app PID, app-specific outbound firewall block
(removed in finally), minimal clean environment PATH only Windows System32/Windows,
no debug library override, default MSYS2 libmpv absent before/during/after.
First no-argument window must map, identify as console-free with the reviewed
native inspector, and close normally. Then raw AVI and H.264/AAC MP4 each open in a separate process using usual release argv. Both generated fixture SHAs are checked before and after each launch. Only process-owned, stable visible foreground client
pixel samples matching alternating red/blue phases count. Require three actual
phase changes from a native client-only in-memory DIB (PrintWindow), no images
persisted or desktop capture. If the graphics stack cannot print the client,
the acceptance probe remains failed/unverified rather than weakening checks.
Every observed module must be exact approved adjacent library or actual
Windows System32/WinSxS; visible playback specifically requires the adjacent
libmpv-2.dll loaded. No runtime logs, screen captures or account data exported.
All three close requests must yield zero exit, not forced termination. Unsuitable
host, unavailable GPU, pixel mismatch, unexpected module path, missing source,
unapproved review, failed cleanup or runtime issue = diagnostic-only.

Only after all three exact candidate ZIP replay modes succeed and both ZIPs/extracted files
are rehashed without change, move both approved packages atomically:
NuvioGPUI-Windows-x64-core-only.zip and NuvioGPUI-CorrespondingSource-core-only.zip, plus SHA256SUMS.
Both include full reviewed notices, project GPL and technical source/runtime
manifest (without local paths/reviewer identity). Deliver together only after
user explicitly authorizes reviewed artifact set. The app ZIP requires no
MSYS2 installation or PATH/manual DLL step; no installer/signing claim. Probe
verification does not imply every playback engine/hardware path/profile/auth
feature works.

## Verified here

The integrated candidate is optional, staged for maintainer review. Python syntax and
23 local tests passed: 11 review/provenance/closure and package contract cases, 8 exact
extraction/AVI cases, and 4 codec fixture checks (including actual encode/decode and
same-pinned-tool deterministic re-encode). Existing audit.py and prepare_runtime.py
are byte-identical to their reviewed authored base. The exact existing synthetic AVI
SHA e6c8aabaaed5e044185adf9013e5876b65c063a5da6bd2a8472c0f6a4138701e was reproduced.
Local installed Debian FFmpeg/ffprobe 7.1.6 produced MP4 SHA
b0c54bf6800aa54622bb72c1439c43f855f7d9f42bad4ca3e82c9c4023cdae2c (993522 bytes),
60.0 seconds; six actual alternating red/blue frame probes and four non-silent stereo
PCM windows passed. Host-specific Windows tool/executable hashes must be independently reviewed. Test-only
MP4 hashes are bound by two same-run independently validated encodes, with optional prior
pin; the local Linux hashes are not future-run pins. The opt-in local codec test generates
its own deterministic AVI in temporary scratch when NUVIO_LOCAL_CODEC_SOURCE_AVI is unset;
no committed media is required.
PowerShell parser and Windows runtime unavailable locally. Source-only launch contract
checked: no-arg once, raw AVI and compressed MP4 separate exact-child runs, both SHA
checks before and after, same adjacent DLL verification, three visible phase changes
per media case, zero normal close. Actual native Windows portable ZIP assembly/replay,
audio-device output and redistribution remain unverified. No Actions invocation,
distribution or actual package assembly occurred.

## Opt-in first-party static provider (not yet release-authorized)

The original `--isolated-msys-root` path remains the default documented signed package route. It is mutually exclusive with `--static-release-archive`. To select the candidate-only first-party provider, omit `--isolated-msys-root` and pass three additional values: `--static-release-archive <exact pinned archive> --provider-review <exact separately reviewed JSON> --provider-review-sha256 <approved digest>`. Archive and provider review must share a separate private runner input directory, disjoint from source, test codec, workspace, common review and binary. Do not supply dynamic roots. This mode requires both reviews and cannot emit even a diagnostic inventory without them. The common `--review` document includes `provider: "mpv-player/mpv-first-party-static-gpl-x64"`, exact `provider_review_sha256`, the exact digest of the installed `tools/windows-portable/static_provider.py`, and the reviewed exact static runtime inventory (app SHA, one DLL name/SHA, empty dynamic roots); omit `package_sources`. All common project commit, project executable correspondence, source, notices, rights, toolchain/probe/fixture pins still apply. The provider review independently binds exact app SHA/project commit, fixed ZIP, immutable producer pins, exact public source closure and private evidence (including rights and security), and explicit BD-J/SDK withheld development scope. Do not use the test fixtures as reviews. There is no current approved real provider review or release output.

The production adapter retains only the exact independently observed 3 cryptographic member hashes, including the shipped `libmpv-2.dll`; the eight exact reviewed withheld BD-J/SDK members are never opened and publicly recorded with null digest, whole-archive binding and central CRC/type/size metadata. No extra DLL or non-DLL runtime is allowed; any unexpected normal/delay import fails against the same pinned package-native Windows inbox policy and the extracted ZIP is rechecked. This is a scoped ordinary local/stream playback development candidate, not full disc-menu parity. Independently authenticated provenance, Windows inbox/module classification, source correspondence and redistribution approvals, and native verification remain requirements. If they cannot be established, no package.

Both routes use a single unchanged native launch script and exact shared ZIP gate: same real raw AVI generation, repeated compressed-media encodes/decodes, exact application and source companion ZIPs, real extracted package, clean no-arg + raw AVI + H.264/AAC MP4 probes, actual module/path/console/shutdown checks, final atomic move only after all checks. Re-read full provider inventory or pinned static provider archive/review/source/evidence hashes after replay; rehash both actual source inputs and candidate ZIPs before publishing. Private evidence and original provider archive/withheld payloads are never shipped. The test codec tools remain independently reviewed and disjoint from both provider and source roots.

Local unit-only contract verification: `PYTHONDONTWRITEBYTECODE=1 python -B -m unittest -v test_provider_assembly test_static_provider test_portable test_prepare_runtime test_codec_fixture`. The new assembly test uses the real shared provider review, exact ZIP build, hash, and extraction path for invented archive/installed-package fixtures. External Windows execution, PE and signed-package trust calls, compressed codec execution are mocked; 39 passed and one explicit actual-codec integration skipped. No Windows/native playback or real provider packaging claim follows, and no new hosted job is requested by this document.


## Explicit scope and engine-complete stop gate

The default executable already discovers adjacent `nuvio_engine.dll` (underscore) and `nuvio-usenet.exe`: dedicated app commit `70e4bb52c4278ef07288c70ef6f33225e7b0bb6b`, `apps/desktop-gpui/src/services/engine.rs:192–215` and `apps/desktop-gpui/src/services/usenet.rs:125–147` search the executable's `binaries/` child first, then adjacent. Torrent enable and use require installed engine + profile opt-in (`engine.rs:63–73,76–161`). The live P2P ABI loader checks exact API 3 and required C exports (`crates/nuvio-engines/src/p2p/ffi.rs:209–305`), upstream [v0.1.9 header](https://github.com/NuvioMedia/nuvio-engine/blob/735b8918a449a7882c8605cf69f1221fdb4e6d54/include/nuvio_engine/nuvio_engine.h#L217-L218). Usenet is a separate process on Windows x64, with a configured provider/indexer and readiness protocol 1 + valid port (`services/usenet.rs:412–456`; `crates/nuvio-engines/src/usenet/engine_host.rs:63–90,178–193`; `sidecar.rs:930–940`); its [pinned operator README](https://github.com/NuvioMedia/nuvio-usenet-engine/blob/aaaf67ef1fd08db4c8e6202816f7a2d51ae10452/README.md#L35-L45) describes stdin/stdout bootstrap and EOF stop, not a CLI `--version` command. Ordinary local video and HTTP(S) playback do not inherently need either engine; enabled torrent/Usenet playback and their engine-backed downloads do. No loader change is needed.

Every reviewed output requires `--scope core-only` or `--scope engine-complete` and an exact common review `package_scope` matching it. Diagnostics with no approved review remain read-only and cannot claim a package scope. Core-only ZIP names, public manifest, receipt and directory explicitly mark the missing P2P/Usenet engines. It rejects either sidecar root in the media-provider inventory; no claim of complete self-contained product. Both core media providers still share the unchanged actual libmpv three-launch release verification.

For **future** engine-complete private staging only, use the existing `sidecars/prepare.py` (canonical original preparation helper, no download/native execution), reviewed `sidecars/usenet-notice-pins.json`, and its exact `sidecars-manifest.json` private stage. Supply all five new values: `--sidecar-stage`, `--sidecar-manifest-sha256`, `--sidecar-review`, `--sidecar-review-sha256`, `--sidecar-source-root`. Common review must bind both sidecar digests and exact `sidecar_contract_sha256`, `sidecar_prepare_sha256`, `sidecar_notice_pins_sha256`. Sidecar roots, source/notice and evidence inputs must live in isolated runner-private paths and helper byte pins must match. The adapter verifies the exact staged preparation record (still `native_tested=false`, `redistribution_ready=false`), exact pinned DLL/EXE hashes/size/kind/machine/normal/delay imports/source identity, exact complete original source and notice sets, and a separate explicit independent source/build/rights/closure review and four nonshippable evidence roles (including constrained transport probe design). Evidence design is not runtime proof. Core and engine roots use one typed common stage with every EXE and DLL independently classified and all imports resolved against known adjacent DLLs or existing Windows inbox policy. No other roots are added implicitly. Private evidence is never a source-companion/notice entry.

Even fully reviewed static staging **always refuses `engine-complete-native-sidecar-gate-not-established` before app/engine startup or candidate ZIP assembly**. The common private staging directory is destroyed. This is deliberate: next real engineering work must provide authentic independently reviewed offline-constrained *app-integrated* torrent local transport/API3 and Usenet protocol1/local transfer probes, exact release/native consumer identity, process/loaded-module/owner and shutdown verification, and the full source/rights evidence. Never start real network clients, use real credentials/content, contact public trackers/NNTP, or weaken common local-media verification. Then and only then extend the exact extracted ZIP allowlist and module gate for the separately typed `nuvio-usenet.exe`, run the dedicated probe **in addition to** unchanged libmpv three launches, and atomically release both exact approved archives after post-probe provider, source, notice, review, probe and ZIP rechecks. Until this work is done the engine-complete route is not an output path.

Synthetic unit verification includes the actual common private staging of app EXE/libmpv DLL/P2P DLL/Usenet EXE, exact independent import/kind contracts, loss/drift of source, notice and nonshippable probe evidence, scope mismatch and no final output even for fully reviewed invented inputs. No real engine binaries, actual network clients or native transport were run.

## Optional inexpensive stored project-owned codec fixture

The existing/default `--compressed-fixture-mode windows-tools` requires the exact separately authenticated Windows FFmpeg/ffprobe prefix/archive provenance and repeats native encoding/decoding on that runner. It is unchanged and remains selectable. The optional `--compressed-fixture-mode stored-linux-fixture` skips only that test-tool installation/execution; the exact candidate ZIP replay, native no-argument window, raw AVI and H.264/AAC MP4 changing-color native frames, adjacent libmpv module/console/path/shutdown checks, two provider reviews, source/licensing and sidecar scope gates remain unchanged.

Stored canonical inputs in `tools/windows-portable/`:

- `fixtures/portable-generated.mp4`: **61,389 bytes**, SHA-256 `1a79e03151b414a57f6b4a3c2074849752d4a055f5ce0df638c8b20c622f6c41` (81,852 base64 characters if a transfer protocol itself needs base64; prefer exact binary). Newly generated, project-owned, no user/fetched/previously held assets. 60s H.264 160×90@6, yuv420p; AAC stereo 48 kHz; red/blue halves swap each second. Distinct test tones first/final two seconds, intentional silence elsewhere.
- `fixtures/portable-generated.receipt.json`: 9,972 bytes SHA `fa17a373839100e40f8d0b8997d4f401dbdc1ed116b9781cedb2460b7f72946e`. Two independent Linux encodes from the freshly generated 15,560,872-byte AVI SHA `e6c8aabaaed5e044185adf9013e5876b65c063a5da6bd2a8472c0f6a4138701e`. Exact recipe, local installed binary version/hash pins, full frame/PCM hashes and detailed identical results. Six real decoded RGB observations at 0.5, 1.5, 2.5, 3.5, 58.5, 59.5 seconds; four non-silent distinct 24,000-frame stereo PCM windows at 0.25, 1.25, 58.25, 59.25 seconds. This is Linux codec evidence, not Windows sound output or native playback evidence.
- `stored_codec_fixture.py`: recipe and validation module SHA `f90fbf0e59b338437e8fc01c1904268a92feba08e4f07d2e80fd729fa24c31a6`. Independent Linux reproduction on the observed local toolchain (Debian FFmpeg 7.1.6-0+deb13u1): run against a new empty absolute scratch dir with `--local-linux-generate --output <new-empty-directory> --ffmpeg-sha256 51ed6e2755d9e0a99607670e0783784be02bde417c933e7fc41ec5693b450983 --ffprobe-sha256 026397cbb06826b42acfaf121526b77b4b08645ef4dd394a43ac0d0b8233f5b1`. Never substitute/downsample user media. Both actual media outputs were byte-identical; only one MP4 retained.
- `portable_fixture_pack.py`: `verified_fixture_pair(work: Path) -> (raw_path, raw_sha, mp4_path, mp4_sha)` canonical fixed paths only, generates raw AVI twice, copies stored compressed bytes twice, checks exact size/hash/byte equality and canonical recipe/receipt before/after, removes repeats. This function is not release approval. A Windows work directory must be a private `RUNNER_TEMP` child. No external media or arbitrary path option exists.

Selecting stored mode requires omission of `--codec-tool-prefix`, `--codec-provenance-dir`, and `test_codec_tools` from review, and `compressed_fixture_mode: "stored-linux-fixture"`, exact `compressed_fixture_sha256`, and explicit independent `stored_fixture` review binding `mode`, asset/receipt/recipe/pack SHA, raw AVI SHA, raw generator/codec validator SHA, exact Linux encoder/verifier SHA, and affirmative flags `project_owned_generated_media_reviewed`, `no_external_or_user_media_reviewed`, `actual_linux_double_encode_evidence_reviewed`, `recipe_and_raw_source_reviewed`, `test_only_not_redistributed`, `rights_reviewed`. Common review, project and original native probe source pins still apply. The mode cannot be selected by a mutable path or synthetic approval; both the actual review digest and independent hard-coded canonical pack pins are required. If a checked file or receipt changes, refuse. Both exact raw and compressed fixture identities are checked after native probe. Neither MP4 nor receipt is shipped in application ZIP. Public package manifest describes Linux encode evidence and two Windows rehydrations separately; no claim of audible Windows sound. Full engine scope remains blocked until the authentic native sidecar protocol/transport gate is established.

Local contract tests: `NUVIO_LOCAL_CODEC_FIXTURE_TEST=1 env -u NUVIO_LOCAL_CODEC_SOURCE_AVI PYTHONDONTWRITEBYTECODE=1 python -B -m unittest -v test_stored_fixture test_sidecar_contract test_provider_assembly test_static_provider test_portable test_prepare_runtime test_codec_fixture` ran 49/49 pass, including actual newly generated local FFmpeg/ffprobe native-original mode, canonical stored pair, both provider assembly branches with real ZIP replay and mocked Windows probe, review/receipt/asset drift and exact scope. No Windows codecs were downloaded; no Windows/engine binaries were executed. Stored fixture is only a technically verified candidate for operator-approved transfer and eventual single native run.
