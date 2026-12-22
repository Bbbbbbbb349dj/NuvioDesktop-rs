# Pinned Windows engine sidecars — private preparation only

Do not run this helper on the owner's existing Windows computer, dispatch a workflow
or install runtime packages solely from this design. It does not download anything or
execute DLL/EXE files. Actual release-byte checks are pending. It requires the
disposable hosted Windows runner for the dedicated private repository and creates a
fresh directory below RUNNER_TEMP, never an installed app directory.

## Provenance and needed inputs

* P2P DLL archive: operator release
  [Nuvio Engine v0.1.9](https://github.com/NuvioMedia/nuvio-engine/releases/tag/v0.1.9),
  source commit 735b8918a449a7882c8605cf69f1221fdb4e6d54. Both whole ZIP SHA-256
  and inner DLL SHA-256/size pinned independently. API 3 is the **expected** interface,
  not a tested ABI by the static reader. The pinned
  [Windows package script](https://github.com/NuvioMedia/nuvio-engine/blob/735b8918a449a7882c8605cf69f1221fdb4e6d54/scripts/build-windows-package-in-container.sh)
  provides exact paths, eight source notices and build metadata. Its
  [verification script](https://github.com/NuvioMedia/nuvio-engine/blob/735b8918a449a7882c8605cf69f1221fdb4e6d54/scripts/verify-windows-package-in-container.sh)
  specifies the required inbox imports and source license comparisons. Do not copy
  the smoke EXE, import library, headers, or other package members into the product.
* Usenet: operator release
  [usenet-desktop-7aa1cabcf859a259](https://github.com/NuvioMedia/nuvio-usenet-engine/releases/tag/usenet-desktop-7aa1cabcf859a259),
  source aaaf67ef1fd08db4c8e6202816f7a2d51ae10452. Exact EXE SHA/size; rename
  to nuvio-usenet.exe only after verification. [Operator notices](https://github.com/NuvioMedia/nuvio-usenet-engine/blob/aaaf67ef1fd08db4c8e6202816f7a2d51ae10452/NOTICE.md)
  identify upstream adaptations and linked dependencies. Supply LICENSE, NOTICE.md
  and 22 desktop-relevant license files from this exact tree as listed and Git-blob
  pinned in usenet-notice-pins.json. Android NDK toolchain notice omitted (Android-only
  build input; verify Windows linked closure independently).

## Corresponding source and approval boundary

Both engine projects use GPLv3 (P2P GPL-3.0-or-later). Notices alone, a release link,
or a GitHub commit ID alone do not fulfill the exact Corresponding Source obligations
of distributing binaries. Review actual complete source and build inputs, including
the applicable patched libtorrent and its exact submodules, build scripts, pinned
Boost/OpenSSL, llvm-mingw linked runtime source and corresponding license notices.
For Usenet include exact source and vendored third_party, rapidyenc native upstream
revision, go.mod/go.sum-resolved full source module closure, linked Go/cgo runtime,
build scripts and applicable MPL-2.0 covered source and other notices. Check source
and version match each real binary; retain accessible corresponding source alongside
any distribution according to applicable license options. Never publish until an
independent qualified review establishes obligations are fulfilled.

The caller supplies a local flat source-evidence directory and JSON object whose
exact keys are SOURCES in prepare.py. Each value has only file, pin, sha256, naming
one separately acquired local source-evidence archive/file. Known Boost/OpenSSL
hashes cannot change; other source archive hashes must come from an independent
reviewed provenance receipt. The script rehashes the bytes; it does not unpack
or assert those archives are complete/pin-authentic just because their JSON says so.
It refuses missing evidence and leaves redistribution_ready=false and
source_review_required=true in manifest. No auto-publish.

Invocation example on an authorized disposable later runner (absolute explicit
paths, all inputs already verified/acquired):

    python prepare.py --engine-zip ... --usenet-exe ... --usenet-notices ... --source-root ... --source-evidence-json ... --output ...

After local staging, sidecars-manifest.json schema 1 lists exact PE roots
(basename, x64, kind, size, SHA256, source, imports including delay imports),
file_allowlist (ONLY two binaries), notice_allowlist (exact paths/hashes/sizes), and
corresponding-source evidence receipts. Feed each PE root into the independently
reviewed Windows PE closure audit together with nuvio-gpui.exe and libmpv root.
Do not infer that every import is inbox; the engine's exact upstream whitelist is
enforced here, but the Usenet and libmpv closure must separately be classified
with the packaging platform's explicit inbox DLL list, allowlist and matching
architecture/hash/provenance checks. No implicit PATH copy, aliases, recursive
package contents, or unrecognized DLLs. Record separate readiness flags:
normal local-libmpv decode, P2P ABI3 engine, Usenet sidecar protocol.

## Before claiming usable sidecars

Static PE metadata does not prove a running engine. On a separately authorized,
verified disposable Windows desktop/subprocess setup prove exact artifact paths,
complete DLL closure, matching API 3, sidecar startup/clean shutdown, scoped
permissions and app routing/diagnostics using only fictitious content and local
loopback fixtures. Verify the app AND each sidecar's network restrictions before
any startup that may reach external services: no DHT, trackers, public peers,
production NNTP servers, real credentials or non-loopback routes. Use only a
synthetic local tracker/peer or local disposable NNTP fixture where supported;
otherwise skip native media-transport checks and mark readiness open. Do not run
a real swarm or service or perform this test on a networked owner machine.
Successful ordinary local-file libmpv playback says nothing about either sidecar.
