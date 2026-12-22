# Exact development archive static inspection

Temporary capped data-only retrieval of the exact approved first-party public
archive; no executable loading, no DLL writes/extraction, no SDK or JAR payload
reads, no archive retention. A first pass rejected duplicate import descriptors;
a separately approved second pass preserved raw descriptor counts. Synthetic
fixture preserved duplicate winspool.drv descriptors and rejected malformed
offsets, path-like names and ambiguous sections. The exact complete ZIP hash
was checked before reading the three regular bounded members. This is GitHub
producer/release SHA provenance, not a detached PGP signature. No runtime or
redistribution approval follows.

Source: https://github.com/mpv-player/mpv/releases/download/git-release/libmpv-v0.42.0-dev-gaf4a2cd74-50751117642-x86_64-w64-mingw32-gpl.zip
ZIP SHA256 8a01b466b84188912ecbd615114039951043ad9b5d3ef05801b6754675372f8e,
68,181,259 bytes, expanded total 166,358,351. Exact membership, sizes, regular
type, no encryption/reparse/traversal/duplicate/unknown path passed.

| Member | Bytes | Central CRC32 | Observed SHA256 (null = not read) |
|---|---:|---|---|
| LICENSE.GPL | 17984 | 586d4cf1 | edaef632cbb643e4e7a221717a6c441a4c1a7c918e6e4d56debc3d8739b233f6 |
| build-details.md | 5793 | 35ef5c27 | e03a7330a5e30fe19dc3f824c7bde878faeefdfa246089caffba858eb548fdf7 |
| libmpv-2.dll | 165215232 | b1ed79cb | a84e22ed22c0b6bb28152c4d05a7dfaff8cd21d0b621450cef9d76bf118ca014 |
| include/mpv/client.h | 86136 | 30d013c8 | null |
| include/mpv/render.h | 36146 | e787ce21 | null |
| include/mpv/render_d3d11.h | 4413 | 005e502c | null |
| include/mpv/render_gl.h | 7328 | e41ef4ed | null |
| include/mpv/stream_cb.h | 9589 | 94ec0228 | null |
| libmpv.dll.a | 91994 | 2ebda9d5 | null |
| libbluray-awt-j2se-1.5.1.jar | 74094 | 433086c8 | null |
| libbluray-j2se-1.5.1.jar | 809642 | 9a04cc56 | null |

LICENSE.GPL exact Git blob 9efa6fbc962836e243e20f7f23db062e2c077d28 verified.
Actual PE AMD64 (0x8664), PE32+, DLL; 130 named exports; 54 mpv_* names
non-forwarded, valid ordinal and file-backed target RVAs; 76 other exports.
No API execution or behavior inferred.

## Exact casefolded normal imports and counts

57 descriptors, 52 distinct casefolded names, ZERO delay import descriptors.
This list is the actual static observation, NOT an inbox/API-set allowlist
or a complete dynamic dependency closure. Independently validate each module
against target Windows policy and actual loading, no unexplained issuers.

```text
api-ms-win-core-path-l1-1-0.dll 1
api-ms-win-core-synch-l1-2-0.dll 1
api-ms-win-core-winrt-error-l1-1-0.dll 1
api-ms-win-core-winrt-error-l1-1-1.dll 1
api-ms-win-core-winrt-l1-1-0.dll 1
api-ms-win-crt-convert-l1-1-0.dll 1
api-ms-win-crt-environment-l1-1-0.dll 1
api-ms-win-crt-filesystem-l1-1-0.dll 1
api-ms-win-crt-heap-l1-1-0.dll 1
api-ms-win-crt-locale-l1-1-0.dll 1
api-ms-win-crt-math-l1-1-0.dll 1
api-ms-win-crt-multibyte-l1-1-0.dll 1
api-ms-win-crt-private-l1-1-0.dll 1
api-ms-win-crt-runtime-l1-1-0.dll 1
api-ms-win-crt-stdio-l1-1-0.dll 1
api-ms-win-crt-string-l1-1-0.dll 1
api-ms-win-crt-time-l1-1-0.dll 1
api-ms-win-crt-utility-l1-1-0.dll 1
advapi32.dll 1
avicap32.dll 1
avrt.dll 1
bcrypt.dll 1
bcryptprimitives.dll 1
cfgmgr32.dll 1
crypt32.dll 1
d2d1.dll 1
dwmapi.dll 1
dwrite.dll 1
gdi32.dll 1
imm32.dll 1
iphlpapi.dll 1
kernel32.dll 2
ncrypt.dll 1
normaliz.dll 1
ntdll.dll 2
ole32.dll 2
oleaut32.dll 3
opengl32.dll 1
rpcrt4.dll 1
secur32.dll 1
setupapi.dll 1
shcore.dll 1
shell32.dll 1
shlwapi.dll 1
user32.dll 1
userenv.dll 1
usp10.dll 1
uxtheme.dll 1
version.dll 1
winmm.dll 1
ws2_32.dll 1
wsock32.dll 1
```

Exact duplicate spellings: KERNEL32.dll+kernel32.dll, ntdll.dll twice,
ole32.dll twice, OLEAUT32.dll once+oleaut32.dll twice. No actual .drv imports.

## Public source pins reported by exact artifact

- mpv af4a2cd74959d5f734f3d772dae7362c661cf740
- LuaJIT b82d612fe6d4d9901e63cb9fb9d7ddd201b03180
- winmd 0f1eae3bfa63fa2ba3c2912cbfe72a01db94cc5a
- FFmpeg a6e9c950d7ca1bba1d137795ffaf3d63366a5a95
- libarchive 2d3a853910193791ca11e71784542603e17f4924
- libsixel a786a6ffd8cd133d1eab149e5b18c1193720067f
- subrandr caf1dc6b85ed47da45a0e33185c4fbfb1adb5616
- uchardet ae6302a016088ad07177f86d417b20010053632b
- windows-rs 65c0c07b5b88ac031cf56acddd9f892efee1634a
- cppwinrt archive SHA256 da75b7047f4615a3db582ed8c75ee327f228b05bb47750621593594d2d0459e1
- MuJS source archive SHA256 506d34882f2620a2fdeb6db63dbb7a8ffd98f417689d8f3c84f2feac275e39a9
- Additional archive SHA256 20bf51cb657b22f02df05815677003f971da5896a7250940fd02bdabab5fe870
  (name not independently identified by permitted output; possibly MuJS patch
  archive; do not treat as verified identity).
- Exact FFmpeg-Builds image manifest digest
  sha256:5622d2b04699cf7390d1786bc63f942c8a99e6caa98eb3c43a81dfc202f4561c
  matches prior public first-party producer evidence.

No raw build-details text, host paths or environment values included. These
are pinned producer records, not independent review of every source file,
licenses, source cache, dynamic library calls, static linking closure, or
native loaded-module identity.
