# First-party Windows libmpv candidate: producer metadata (2026-12-22)

For this initial metadata-only pass, no archive, signing key, signature asset, dependency-cache artifact, DLL or
private project data was downloaded or executed. No workflow was dispatched.
Prefer the pinned December development job for **further verification**, not an
untested production distribution. It contains three checked recent FFmpeg fixes
absent from the November stable binary, but is explicitly a development build.

## Exact artifact identity

| | Stable v0.42.0 | Development December 21 |
|---|---|---|
| mpv source | b0841e8c4d156b8403dc1876c4cbd9011eb583f3 | af4a2cd74959d5f734f3d772dae7362c661cf740 |
| operator tag | v0.42.0 | git-release (mutable; never use its latest name alone) |
| exact ZIP filename | libmpv-v0.42.0-x86_64-w64-mingw32-gpl.zip | libmpv-v0.42.0-dev-gaf4a2cd74-50751117642-x86_64-w64-mingw32-gpl.zip |
| bytes | 65,742,725 | 68,181,259 |
| ZIP SHA256 | b99e0d183024ae479d1b36a93fa262c0297dfb025b99715b98da377ffb6c2913 | 8a01b466b84188912ecbd615114039951043ad9b5d3ef05801b6754675372f8e |
| CI run/job | 41936479105 / 126946096969 | 50751117642 / 156608059511 |
| exact artifact ID | 13374907940 (expires 2027-02-02) | 17417282675 (expires 2027-03-21) |
| staged libmpv-2.dll byte count in CI log | 159,640,576 | 165,215,232 |
| recorded FFmpeg commit | baa68e68b34e2de912eb7e94342cebd2545f05ed | a6e9c950d7ca1bba1d137795ffaf3d63366a5a95 |
| actual container manifest digest | sha256:146dd9a98dbd12705cc0c2c56d0bb81f83f2f02f1828c83cc08242e64b810fbd | sha256:5622d2b04699cf7390d1786bc63f942c8a99e6caa98eb3c43a81dfc202f4561c |

The exact asset SHA256 and length match three independent upstream records:
release metadata, the same win64-gpl job's upload log, and the same run's
artifact metadata. The upstream publish script obtains the exact Actions ZIP
rather than repacking it. No separate build attestation was located or verified.
Evidence:
- [Stable release](https://github.com/mpv-player/mpv/releases/tag/v0.42.0)
- [Stable win64-gpl job](https://github.com/mpv-player/mpv/actions/runs/41936479105/job/126946096969)
- [Development release](https://github.com/mpv-player/mpv/releases/tag/git-release)
- [Exact development job](https://github.com/mpv-player/mpv/actions/runs/50751117642/job/156608059511)
- [Exact artifact metadata](https://api.github.com/repos/mpv-player/mpv/actions/runs/50751117642/artifacts)
- [Development publication recipe](https://github.com/mpv-player/mpv/blob/af4a2cd74959d5f734f3d772dae7362c661cf740/ci/publish-release.sh)

Stable detached ASCII signature metadata: 228 bytes, SHA256
10bd2d452a3d799f46216ecbd843542363ce469af5153b8662f74bebff1ff226.
GitHub verifies annotated tag b985c3634ef056b185e3f13c7ac597b3611f5774. Its
verified tag signature's issuer fingerprint, decoded from published textual
signature packet metadata, is D83F25E44BD6B948724AB75F6580132338ABD4E2
(maintainer kasper93, key ID 6580132338ABD4E2). This is the **tag signer**, not
proof of the archive signer's fingerprint. If evaluating stable further,
authenticate the maintainer's published key independently, verify the full
fingerprint and any signing subkey chain, verify exact ZIP and .asc size/digest,
then use a private GNUPGHOME and `gpgv --keyring <verified keyring> ZIP.asc ZIP`;
require successful explicit signature and intended full signer identity.
No detached signature listed for the development ZIP: same-job digest linkage
is strong but not a detached signature.

## Immutable producer provenance for December

The exact development upstream image is no longer merely a mutable tag.
FFmpeg-Builds run 50643045110 head ffcad35d070bd4931eca7d11357d5bf17a106f5a
(Dec20 15:20 UTC), variant job 156269885037, pushed platform image
sha256:fe5ff28246e1a7df404ada628db48a49f4edafeb5650d70c3a557b1913c2a967.
Its merged image job records at 15:38:12 the exact
sha256:5622d2b04699cf7390d1786bc63f942c8a99e6caa98eb3c43a81dfc202f4561c
manifest subsequently pulled by mpv job on Dec21. This is a digest match,
not matching dates. Same run's download-cache artifact ID 17372069900,
2,257,421,470 bytes, SHA256 f8e293baf21cf24b872356adead87a5450c449f64b5014d4789119a2fb166ac6,
unexpired as of this receipt, expiration 2027-01-03T15:20:20Z. This is source
cache metadata; actual contents still require independent review.
- [Builder exact merge log](https://github.com/FFmpeg-Builds/FFmpeg-Builds/actions/runs/50643045110/job/156272638301)
- [Source cache artifact](https://github.com/FFmpeg-Builds/FFmpeg-Builds/actions/runs/50643045110/artifacts/17372069900)
- [Pinned builder source](https://github.com/FFmpeg-Builds/FFmpeg-Builds/tree/ffcad35d070bd4931eca7d11357d5bf17a106f5a)
- [Maintainer source-cache guidance](https://github.com/FFmpeg-Builds/FFmpeg-Builds/issues/678)

Stable actual container digest recorded, but matching builder revision/cache
unresolved from accessible public historical metadata. Do not select one by date.

## Exact development build flags and extra mpv-side sources

Same-job observed FFmpeg: git-2026-12-21-a6e9c95 / full identity above;
libavcodec 63.31.102, libavfilter 12.13.100, libavformat 63.22.100,
libavutil 61.22.101, libavdevice 63.6.100, libswresample 7.7.100,
libswscale 10.6.100. FFmpeg has --enable-gpl --enable-version3 and
--enable-static --disable-shared --disable-doc --disable-programs, with
--disable-librav1e --disable-librsvg --disable-openal (after container settings).
Exact FF_CONFIGURE appears in the upstream job log; use its full recorded values,
not a new guessed configuration. The actual mpv runtime configuration includes
-Dgpl=true, -Dlibmpv=true, -Dtests=true, -Dprefer_static=true,
-Ddefault_library=shared, -Dforce_fallback_for=mujs, -Dmujs:default_library=static,
-Dlua=luajit, Windows D3D11, Vulkan, AMF, libcurl, libarchive, Blu-ray, DVD,
SDL2 audio/gamepad/video, shaderc, sixel, spirv-cross, subrandr, uchardet,
vapoursynth, zimg and rubberband. The committed build recipe and actual CI
reported feature list/configuration are both necessary source evidence.

| Extra component built by mpv (not simply container) | Actual identity evidence, December job |
|---|---|
| FFmpeg | full Git commit a6e9c950d7ca1bba1d137795ffaf3d63366a5a95, confirmed actual log |
| LuaJIT | branch v2.1, reported 2.1.1795877850; exact checkout SHA not in log |
| libsixel | reported 1.8.7-r2, default HEAD clone; exact SHA not in log |
| libarchive | reported 3.9.0, default HEAD clone; exact SHA not in log |
| uchardet | tag v0.0.8, log detached actual ae6302a016088ad07177f86d417b20010053632b |
| subrandr | actual compiled v1.5.0, clone afishhh/subrandr default HEAD; exact SHA and Cargo source closure not in log |
| cppwinrt | pinned recipe 2.0.250303.1 tag tarball, no job-visible actual checksum |
| windows-rs | recipe tag 73, actual log detached 65c0c07b5b88ac031cf56acddd9f892efee1634a; winmd submodule reported 0f1eae3 only |
| MuJS | log Installed 1.3.8 revision 1; upstream wrap source SHA256 506d34882f2620a2fdeb6db63dbb7a8ffd98f417689d8f3c84f2feac275e39a9, wrap tag mujs_1.3.8-1; patch-file tree pinned at wrap tag |

Build recipe [development version](https://github.com/mpv-player/mpv/blob/af4a2cd74959d5f734f3d772dae7362c661cf740/ci/build-mingw64-full.sh).
New recipe emits build-details.md into both artifact and Actions step summary.
[build-details.py](https://github.com/mpv-player/mpv/blob/af4a2cd74959d5f734f3d772dae7362c661cf740/ci/build-details.py)
explicitly records Git checkouts (full commits/remotes), source archives and
hashes, compiler/environment, plus script appends pkg-config version inventory.
Public job HTML and check-run output available in this read-only session do not
expose the full generated summary; do not guess missing SHA by date. Later,
if independently authorized to acquire exact archive, its own build-details.md
is the next source-evidence input (but still need exact container-cache and all
linked source obligations). Preserve it, do not claim it alone satisfies GPL.
[Immutable MuJS wrap](https://github.com/mesonbuild/wrapdb/blob/mujs_1.3.8-1/subprojects/mujs.wrap)
pins source URL/hash and patch directory. Patch sources belong with build inputs,
not just vanilla MuJS. Actual wrap patch archive SHA unavailable from web lookup.

The job reports linked direct pkg-config versions: libplacebo 7.396.0,
libass 0.17.5, subrandr 1.5.0, libcurl 8.23.1-DEV, dvdread 7.1.1,
dvdnav 7.0.1, mujs 1.3.8, lcms2 2.20, libarchive 3.9.0, libbluray 1.5.1,
luajit 2.1.1795877850, rubberband 4.0.0, SDL2 2.33.0, uchardet 0.0.8,
vapoursynth 82, zimg 3.0.6, zlib 1.4, shaderc 2026.5.0,
libsixel 1.8.7-r2, spirv-cross-c-shared 0.68.0, Vulkan 1.4.368,
ffnvcodec 13.1.15.1.2, libva/libva-win32 1.25.0. These are reported
versions, not proof of complete exact static closure.

## Security update comparison (selected official fix commits, not all advisories)

Official FFmpeg 9.1 was released Nov20, after stable mpv's actual linked FFmpeg
snapshot. Checking GitHub ancestry for referenced fixes:
- CVE-2026-156405: fbe56a14c9a03b6ed80a353ea335914ac66b135a.
- CVE-2026-156404: 7323bf25e958e792db040fad9aef7b6ad47fed0c.
- CVE-2026-151042: 8bebb7767c5f3b7d7ff0b80979550a876c7f42b6.
All three are absent from stable (build commit strictly behind fix), and ancestors
of the December development exact FFmpeg commit. Other known advisories have not
been exhaustively assessed. Ancestry does not preclude later regressions or prove
whole dependency closure safe. No vulnerability reproduction performed.
Sources: [FFmpeg release](https://ffmpeg.org/download.html), [CVE-156405](https://github.com/advisories/GHSA-q3hp-mj5p-mggf),
[CVE-156404](https://github.com/advisories/GHSA-2h36-9jw2-qrp6),
[CVE-151042](https://github.com/advisories/GHSA-gff5-w2m5-crvf).

## Exact package layout and minimal future verification

Upstream build script and same-job ls show development archive root contents:
- libmpv-2.dll: 165,215,232 B; standalone static-dependency Windows DLL.
- LICENSE.GPL: 17,984 B, repo Git blob 9efa6fbc962836e243e20f7f23db062e2c077d28;
  this is GPL **v2 text**, not alone the complete GPLv3 combined-build obligations.
- libmpv.dll.a: 91,994 B (import library, not runtime).
- libbluray-awt-j2se-1.5.1.jar (74,094 B) and libbluray-j2se-1.5.1.jar (809,642 B).
- build-details.md (5,793 B).
- include/mpv/{client.h,render.h,render_d3d11.h,render_gl.h,stream_cb.h}; exact source
  blobs at pinned mpv commit. Stable same layout except no build-details.md,
  stable DLL 159,640,576 B and second JAR 808,926 B.

Public release notes designate combined GPL build GPLv3. FFmpeg exact source
COPYING.GPLv3 Git blob 94a9ed024d3859793618152ea559a168bbcbb5e2. MuJS source
COPYING Git blob aa8805f2882338af006fc48b2eb41d6135e6b772. Do not infer the
remaining static-linked notices from these or version strings; obtain exact
source notices and corresponding source of all linked code, including applicable
build inputs, source archives, submodules, build/rebuild recipes and linked
compiler/runtime material. No legal sufficiency conclusion.

A future independently authorized verifier may retrieve ONLY exact pinned
development ZIP (not mutable latest), validate full SHA/size against both public
artifact and release metadata, allowlist expected root names and headers, refuse
links/traversal/case duplicates/unknown members, bound total expanded size and
DLL size, verify x64 PE32+ DLL type and parse normal/delay imports. The package
claims static linked dependencies; actual non-inbox imports remain unverified
until PE audit. Stage only independently approved runtime requirements, do not
copy import library/headers or arbitrary jars as runtime. Preserve notices and
exact build-details. For basic local video, Java Blu-ray JARs are outside the
normal expected path, but do not claim menu support or omit them from a full
distribution without exact review. Require real native same-artifact decode
with independently proven loaded-library identity using only generated local
media and an isolated runner. No public media or credential-bearing account.
This may avoid 146 runtime package installations, not the independent full-source
review or actual native verification. No approval or distribution implied.

Subsequent narrowly scoped static inspection of the exact public development archive is documented in [the separate receipt](first-party-static-inspection.md); no DLL execution or native product test occurred.
