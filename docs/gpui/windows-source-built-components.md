# Source-built Windows playback: component checkpoint

This does not replace the previously built Windows EXE. There is no new downloadable app or DLL here. The goal is ordinary extract-and-play Windows distribution without asking users to install MPV or a compiler.

## What was actually exercised

* The exact [FFmpeg 8.1.4 source archive](https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz) (11,782,376 bytes; SHA-256 `8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac`) was checked with FFmpeg's accompanying detached signature and the exact documented primary public fingerprint `FCF986EA15E6E293A5644F10B4322F04D67658D8`. [The verifier](../../tools/windows-portable/source-build/acquire_ffmpeg_source.py) prints the fixed input plan offline by default. [Receipt](../../tools/windows-portable/source-build/ffmpeg-source-verifier-receipt.json). These are source inputs, not third-party runtime binaries.
* Built and linked six ordinary Linux FFmpeg shared libraries from that source. The [C public-API smoke](../../tools/windows-portable/source-build/verify_media.c) checked all six reported the expected version/license profile. On the exact [project-generated 61,389-byte fixture](../../tools/windows-portable/fixtures/portable-generated.mp4), it decoded all 360 H.264 frames and found the expected 59 alternating red/blue transitions. It decoded 2,880,512 AAC stereo sample frames (RMS left 952.69, right 646.02, difference 1150.67); the [generated SRT](../../tools/windows-portable/source-build/synthetic.srt) decoded to the expected cue. This is actual software media decoding, not display, audible-device or Windows evidence.
* The separate genuine Windows x64 UCRT cross-build linked `avcodec-62`, `avformat-62`, `avfilter-11`, `avutil-60`, `swresample-6` and `swscale-9` DLLs (7,184,896 bytes combined). [Individual byte counts, SHA-256 and static import names](../../tools/windows-portable/source-build/ucrt-dll-receipt.json). The configured subset includes H.264/AAC, raw RGB conversion, Matroska/MP4/AVI, SRT/ASS, SChannel and HLS. GPL, nonfree and version3 configure options were disabled; this is a build-profile observation, not distribution clearance. A separate mingw-w64 winpthreads source build supplied the actual named pthread imports. A separate software-only libplacebo link avoided adjacent libgcc/libstdc++ DLL dependencies; its statically linked runtime source and notices still need review. No target code was executed.
* The [Linux](../../tools/windows-portable/source-build/configure_build_native.sh) and [Windows cross-build](../../tools/windows-portable/source-build/configure_build_ucrt.sh) scripts preserve the actual configure invocations and macro checks. They assume an already-authenticated, privately extracted source directory and, for the Windows trial, separately verified build tools. They are **not** an installer or a complete reproducible libmpv release recipe. No component binaries, compiler packages, vendor archives or raw workstation logs are added.
* The existing independent packaging checks now support a third, [source-built, exact-recipe provider](../../tools/windows-portable/SOURCE-BUILT-PROVIDER.md) in addition to the prior providers. The [draft generator](../../tools/windows-portable/DRAFT-SOURCE-BUILT.md) hashes only explicitly selected upstream inputs/receipts and independently supplied evidence, reports gaps, and cannot approve its own drafts. It preserves the exact ZIP replay and mandatory native three-launch checks. 81/81 combined local tests passed: actual generated media/ZIPs and real PE table parsing, **simulated Windows process boundaries**.

## Recheck the Linux media observation

On a Linux host with the privately built libraries, from the checkout root (adjust `P` to their actual prefix):

```sh
P=/absolute/path/to/ffmpeg-8.1.4-native-prefix
export PKG_CONFIG_PATH="$P/lib/pkgconfig" PKG_CONFIG_LIBDIR="$P/lib/pkgconfig"
cc -std=c11 -O2 tools/windows-portable/source-build/verify_media.c \
  $(pkg-config --cflags --libs libavformat libavcodec libavfilter libavutil libswscale libswresample) \
  -lm -o verify-media-native
echo '1a79e03151b414a57f6b4a3c2074849752d4a055f5ce0df638c8b20c622f6c41  tools/windows-portable/fixtures/portable-generated.mp4' | sha256sum -c -
LD_LIBRARY_PATH="$P/lib" ./verify-media-native tools/windows-portable/fixtures/portable-generated.mp4 \
  tools/windows-portable/source-build/synthetic.srt
```

## Subsequent checkpoint: libmpv links; nothing shipped

The narrow source-build trial now includes **libmpv 0.42.0** itself. The actual x86-64 Windows DLL is 3,163,342 bytes, SHA-256 `ec48a0d005cfc6ded9505e9f8d1fe9beb0015aaad26793b486f94b98080d5867`. The library was compiled with the software render API, WASAPI and Win32 threads, and a distinct maintained, source-built subtitle stack: FreeType 2.15.0, FriBidi 1.0.18, HarfBuzz 15.2.0 and libass 0.17.5 with DirectWrite. No font files are required as build evidence here. The earlier exploratory versions were not used. No binaries are in this commit.

| Observed in the exact cross-build | Result |
| --- | --- |
| DLLs reachable through declared imports from libmpv | 13; 16,942,945 bytes combined |
| Internal dependency edges / imported names verified against actual exports | 23 / 1,231 |
| libmpv named exports present | 54, including all 24 client/render symbols checked by the probe |
| Additional delayed imports unique to these files | None observed |
| External Windows/API-set import names | 31 recorded, not certified on a clean Windows system |
| Dedicated diagnostic clients | Actual software-render and subtitle clients cross-linked; neither Windows program was executed |

[PE observations](../../tools/windows-portable/source-build/mpv-narrow-stack-static-receipt.json), [actual configured feature headers](../../tools/windows-portable/source-build/narrow-five-header-config-receipt.json), [mpv configure and final relink recipe](../../tools/windows-portable/source-build/mpv-actual-recipe.json), [matching mpv component record](../../tools/windows-portable/source-build/mpv-component-receipt.json), [subtitle source/ABI evidence](../../tools/windows-portable/source-build/subtitle/maintained/maintained-build-receipt.json), [software render client](../../tools/windows-portable/source-build/verify_mpv_sw.c) and [subtitle diagnostic source](../../tools/windows-portable/source-build/subtitle/maintained/subtitle_abi_smoke.c).

A second read-only verifier replayed the same import/symbol checks on all 13 files and obtained the exact recorded result. It checks the fixed receipt, exact expected DLL hashes and the host objdump identity before parsing; it never loads a target DLL. From an ordinary checkout:

```sh
# No filesystem/target inspection beyond bundled receipt, no network:
python3 -B tools/windows-portable/source-build/verify_narrow_stack.py
# For an authorized builder with precisely the narrow private prefixes:
python3 -B tools/windows-portable/source-build/verify_narrow_stack.py --build-root /path/to/isolated-narrow-build
```

These checks do **not** show that Windows resolves the external system libraries, that the app finds the adjacent DLL, that WASAPI produces audible output, that an ASS subtitle actually rasterizes in Windows, or that dynamically loaded dependencies and source/notices are complete. The narrow build intentionally has no D3D11 renderer/hardware decoder. Matching static GCC compiler-runtime source/build provenance, release terms, source companion, ordinary formats, native package replay and separate torrent/Usenet gates remain open. No Actions dispatch.

## Remaining before a downloadable replacement

The narrow source-build trial is not ordinary codec coverage. With the narrow stack now cross-linked, bind each actual DLL to reproducible build/source/notice evidence; enumerate dynamic and delay-loaded dependencies, including compiler support; then test the exact packaged app, not just FFmpeg or a standalone probe. Preserve clean, console-free sign-in startup. Test real synthetic playback, seeking and shutdown in Windows without ambient mpv or modified PATH. HEVC/VP9/software AV1, audio output, D3D11 hardware decode/presentation, HDR and real hardware remain unverified. A compiled native AV1 codec symbol alone does not demonstrate a working software decoder. The engine-complete package must independently verify P2P and Usenet, not infer them from local-file success. Full application visual parity, macOS and final independent review remain open. No Actions dispatch at this checkpoint.
