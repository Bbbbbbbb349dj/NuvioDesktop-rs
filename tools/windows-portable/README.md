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
   mingw-w64-ucrt-x86_64-mpv only there; the deterministic raw AVI fixture needs no recording software.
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
   Installed system FFmpeg decoded four alternating exact phases locally as
   separate generator verification; Windows runner needs no external FFmpeg
   executable to create or play the fixture.
5. Put these scripts under tools/windows-portable/:
   portable_pipeline.py, audit.py, prepare_runtime.py,
   verify-portable-windows.ps1.
   Run test_portable.py and test_prepare_runtime.py before hosted stage. Inventory invocation, in one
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

    --review "$reviewJson" --review-sha256 "$explicitlyApprovedSHA" --source-dir "$privateSourceDir" --probe "$env:GITHUB_WORKSPACE/tools/windows-portable/verify-portable-windows.ps1" --console-inspector "$env:RUNNER_TEMP/no-console.exe" --output "$env:RUNNER_TEMP/nuvio-portable-reviewed"

Builder stages only exact audited files in a fresh private directory, creates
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
native inspector, and close normally. Then actual generated local fixture opens
using usual release argv. Only process-owned, stable visible foreground client
pixel samples matching alternating red/blue phases count. Require three actual
phase changes from a native client-only in-memory DIB (PrintWindow), no images
persisted or desktop capture. If the graphics stack cannot print the client,
the acceptance probe remains failed/unverified rather than weakening checks.
Every observed module must be exact approved adjacent library or actual
Windows System32/WinSxS; visible playback specifically requires the adjacent
libmpv-2.dll loaded. No runtime logs, screen captures or account data exported.
Both close requests must yield zero exit, not forced termination. Unsuitable
host, unavailable GPU, pixel mismatch, unexpected module path, missing source,
unapproved review, failed cleanup or runtime issue = diagnostic-only.

Only after exact candidate ZIP replay succeeds and both ZIPs/extracted files
are rehashed without change, move both approved packages atomically:
NuvioGPUI-Windows-x64.zip and NuvioGPUI-CorrespondingSource.zip, plus SHA256SUMS.
Both include full reviewed notices, project GPL and technical source/runtime
manifest (without local paths/reviewer identity). Deliver together only after
user explicitly authorizes reviewed artifact set. The app ZIP requires no
MSYS2 installation or PATH/manual DLL step; no installer/signing claim. Probe
verification does not imply every playback engine/hardware path/profile/auth
feature works.

## Verified here

Python syntax and 14 synthetic tests passed (6 audit/policy plus 8 extraction/fixture cases): approval and exact package
version binding, missing/unreviewed legal/source state, inventory drift,
recursive dynamic roots/rejection of unsafe or missing roots, synthetic ZIP
payload/readback and strict exact docs/path/digest rejection, deterministic
moving raw AVI verification. Installed system FFmpeg genuinely decoded its
first four alternating phases with exact pixel readbacks. Local Linux guard returned diagnostic-only (no DLL read or
portable ZIP). PowerShell parser/Windows runtime not available locally.
Authenticated isolated package stage, source correspondence, actual portable
build, and distribution remain pending explicit future runner approval.
