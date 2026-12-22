# Native platform verification

## Windows

**Passed:** local locked, offline GNU-target type checking of the native GPUI
application and Windows dependency graph on 2026-12-20. The staged-toolchain
run completed in 1m 45s after caching partial earlier work; a fresh check
after removing an unused import completed without warnings in 7.98s. No
Windows-specific app source fix beyond that import was needed in this snapshot.
The checked GPUI lockfile SHA-256 was
`d5871d3ebee1183d8b98d47c9c19be220ca197255d6d98bdd8aacddb919be8b4`.

The local cross-check targets `x86_64-pc-windows-gnu` from x86_64 Linux with
Rust 1.100.1, the pinned GPUI workspace lockfile, and cached Cargo dependencies.
The first attempt reached native dependency builds but stopped because
`x86_64-w64-mingw32-gcc` was absent. The temporary target and cross-toolchain
are isolated from the host installation and the Linux build. The retry used
Debian trixie's MinGW GCC 14.2 POSIX toolchain, MinGW headers 12.0.0, and
binutils 2.44, extracted into a disposable directory rather than installed
on the host. The separately extracted GCC package supplies a `-posix`
binary; expose it under the standard `x86_64-w64-mingw32-gcc` name in
the temporary bin directory too, since `windres` calls that name directly.
No provider or account services were contacted.

With the cross tools on `PATH` and the Rust target already installed, run
from `apps/desktop-gpui`:

```sh
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$CC_x86_64_pc_windows_gnu"
CARGO_TARGET_DIR=/path/to/temporary/target CARGO_BUILD_JOBS=1 \
  cargo +1.100.1 check --locked --offline --target x86_64-pc-windows-gnu
```

This is a debug-profile type check, not a build of the recommended native
Windows MSVC configuration. GPUI 0.3.0's D3D11 renderer intentionally writes
empty shader files for a non-Windows debug cross-check. Native Windows release
verification requires a Windows SDK containing `fxc.exe` (or actual shader
outputs from a matching Windows build) and a trusted libmpv runtime that
matches the executable. No Windows GUI, executable link, installer,
file/protocol association, hardware decoding, or playback was tested here.
Completed-file deletion is unavailable on Windows by design until a safe
Windows implementation exists; this is independent of the build check.

## macOS

No Apple SDK or macOS runtime was available. The managed-download deletion
source uses rustix 1.1.6's documented Apple `renameat_with` path and
`RenameFlags::NOREPLACE`, which maps to `RENAME_EXCL` on Apple. That is an API
inspection, not type checking, native compilation, or an APFS test.
Verify an actual native build with Xcode tools, system integration and Metal
presentation on macOS before claiming compatibility.

### Recovered full-app source check (2026-12-21)

With the changes following M9, the separate GPUI application again passed
`cargo +1.100.1 check --locked --offline --target x86_64-pc-windows-gnu`
under the staged Debian MinGW toolchain. The first cold attempt stopped in
GPUI's resource compiler because `windres` invoked the ordinary
`x86_64-w64-mingw32-gcc` name; exposing the existing staged POSIX compiler
under that name fixed the tool invocation, and the retry finished in 46.11 s.
Tiny C and Rust probes also produced PE32+ x86-64 files. **Neither probe is
the application.** No linked app, Windows release shaders, native display,
hardware decoder, MSI/NSIS installation or Windows execution was verified.
No CI or production account was used.

For the release link, the locked GPUI D3D11 renderer requires eight matching vertex/pixel
shader pairs (`vs_4_1`, `ps_4_1`) from the pinned HLSL. On this host the actual upstream
release build script stopped before linking because FXC and genuine precompiled shader
objects were unavailable. Its debug placeholders were zero bytes; they are not acceptable
as release shader inputs. No application PE or usable Windows installer is claimed.

A second local check built WineHQ's native Linux **vkd3d 1.17** compiler and fed it all
16 original HLSL entry points with the pinned SM 4.1 profiles. Only `opaque_quad_ps`
produced a DXBC container (460 bytes); the others rejected struct stores and/or
`SV_ClipDistance`. No source, stage or shader profile was changed. That incomplete set
cannot be used to produce or claim a usable Windows app.
