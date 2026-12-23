# Local native Nuvio GPUI packaging

`apps/desktop-gpui/tools/package-native/package.py` assembles an explicitly selected,
already-built binary. It does not invoke Cargo, fetch dependencies, upload packages, touch
running app settings, or register itself on the packaging host. Its default output contains
no URL association. The package/app ID is `io.github.kernexshadow.NuvioGPUI` and the executable
is `nuvio-gpui`. No distribution files, associations, or shortcuts belonging to the Tauri
fallback are overwritten. The shared application storage format is unchanged.

Run with Python 3.11+ from the repository root. Supply a **new output directory** on each run.
The package version comes from the GPUI Cargo manifest; use a corresponding known build.
The tool records the binary input hash and, for single-file outputs, the package hash.
Application assets, configuration, downloads, credentials, signing identities and test data
are not collected from the host. Branded icons and the project's GPL license are copied from
the source checkout. When including an external runtime, supply its own applicable notices
and comply with its redistribution terms before distributing the resulting package.

## Debian Linux

Requires `dpkg-deb`, GNU `readelf`, and `desktop-file-validate`.
Supported assembly architectures: native GNU/Linux amd64 and arm64 binaries. The tool reads
the linked sonames and glibc ABI from the selected ELF instead of assuming they match the
host. Unmapped sonames are rejected. The package depends on the system libmpv 2 ABI, Vulkan
loader, and font stack instead of silently bundling a host runtime.

```bash
PY=apps/desktop-gpui/tools/package-native/package.py
python3 "$PY" linux --binary /path/to/nuvio-gpui --output /path/to/new-deb-output
bash apps/desktop-gpui/tools/package-native/smoke-linux.sh \
  /path/to/new-deb-output/nuvio-gpui_0.1.0_amd64.deb /path/to/nuvio-gpui
# Optional, operator-run installation after reviewing the package:
# sudo apt install /path/to/new-deb-output/nuvio-gpui_0.1.0_amd64.deb
```

The desktop entry advertises common local media types and uses one local path (`%f`).
`--enable-protocol` adds a separate `nuvio-gpui:` desktop handler using
`nuvio-gpui --open-uri %u`; it does not change user's default association. Enable it only
after verifying the particular binary implements this entry point. The package never
claims the original scheme from the fallback.

### Verified locally

- Debian 13 build host; package assembled from existing **debug** Linux amd64 executable
  (no release build attempted). Binary SHA-256:
  `ca3e1d4613936340668497628ee249c5c54b0e8b1484c9e8e0d7456acabd2e5f`.
- `nuvio-gpui_0.1.0_amd64.deb` (22,544,876 bytes; recorded smoke package SHA-256
  `581ce60461f58d610b9a339e852fb40721182d739688b8dc4b0b30dde6a236ef`).
  Package hashes can change with staging timestamps. Runtime metadata requires glibc 2.39+,
  libmpv2 and Vulkan. It does not include a libmpv binary.
- `dpkg-deb --extract` and control inspection passed. Packaged executable matched the input
  byte-for-byte; executable/icon/desktop entry/license were the only files. No maintainer
  scripts or symlinks. `desktop-file-validate` passed. The extracted binary answered
  `--help` and returned exit code 1 with the expected message without a display and without
  writing isolated config/data. This did not install dependencies system-wide or test a
  real display, desktop icon lookup, installed playback, or a cold/warm URL association.
  The available host does not provide usable native X11/Wayland IPC for this launch test.
  The optional `smoke-linux.sh … --dpkg-unpack` exercises real unpack/removal in a
  disposable dpkg root when run with an ownership-capable local setup. The unprivileged
  cloud test could not set uid/gid ownership on unpack; it did not alter the host or proceed
  to configuration. Use standard privilege/ownership tooling on a suitable local test host.

## Windows NSIS

Requires local `makensis`. Select a **trusted** x64 or arm64 `nuvio-gpui.exe`, an adjacent
`libmpv-2.dll`/ `mpv-2.dll` appropriate to that artifact, and enumerate every required
companion DLL with a separate `--runtime`. Supply exactly one libmpv alias and the
runtime license/notices applicable to those explicit files. Before running NSIS,
the packager checks matching PE machine and DLL flags, then reads the EXE's and
all supplied DLLs' ordinary and delay-load PE import tables. Every declared
non-inbox dependency must also be explicitly supplied. This is offline
validation only: the packager does not search the host, fetch any runtime,
include additional files, execute selected binaries, or bundle Windows inbox DLLs.
If a diagnostic names a missing dependency, supply an authorized, vetted
same-architecture redistributable DLL and its notices, or choose another vetted build.

The inbox list is a conservative Windows 10/11 baseline; an API-set name does
not prove a specific OS update provides that contract. Programmatic loading,
export forwarders, symbol/ABI compatibility, OS redistributable eligibility,
Authenticode trust and actual device behavior are outside static validation.
A structurally valid PE is not necessarily a trustworthy executable.

```powershell
python apps/desktop-gpui/tools/package-native/package.py windows `
  --binary C:/build/nuvio-gpui.exe `
  --runtime C:/trusted/libmpv-2.dll --runtime-license C:/trusted/RuntimeNotices.txt `
  --output C:/build/new-installer-output
```

The installer is per-user. It installs into its own folder, requires a new directory,
and uses a separate shortcut and Add/Remove Programs entry. Uninstall deletes only known
payload names and registry entries still pointing to this installation; it never
recursively deletes the directory or removes application settings. A local upgrade
requires uninstall first. Adding `--enable-protocol` offers a **deselected by default**
installer component for `nuvio-gpui:`; it uses a quoted executable and one quoted URI
argument. Leave it off until real cold and warm handling passes on Windows.
Synthetic PE/parser and NSIS source tests passed locally; an actual NSIS build,
Windows install/uninstall, libmpv loading, and protocol handling were **not** verified.

## macOS app and disk image

Run on macOS with Apple toolchain utilities (`otool`, `lipo`, and `hdiutil`).
Select an x86_64, arm64, or universal Mach-O artifact. To bundle libmpv, select each
required relocatable dylib and its notices explicitly. Dylib architecture slices
must cover the app. A bundle with no selected runtime relies on operator-supplied
libmpv; it is **not** a standalone playback package. A Homebrew build with
hard-coded non-system paths is not suitable for bundling unchanged.

```bash
python3 "$PY" macos --binary /path/to/nuvio-gpui \
  --runtime /trusted/relocatable/libmpv.2.dylib \
  --runtime-license /trusted/RuntimeNotices.txt --output /path/to/new-dmg-output
# Use --bundle-only to stage an .app for an operator's local signing process.
```

An optional `--enable-protocol` declares only `nuvio-gpui:` for this bundle.
Use only when the selected app handles both launch and subsequent Open URL events.
The script produces local unsigned output. Downloaded unsigned builds are subject to
Gatekeeper. It never requests, stores, or transmits signing secrets. For distribution,
an operator with a Developer ID may sign explicitly (dylibs and other owned nested code
first, then the bundle) using identities already in their Keychain, verify with
`codesign --verify --deep --strict`, and create a local DMG from the signed app with
`hdiutil create -volname 'Nuvio GPUI' -srcfolder '/path/to/Nuvio GPUI.app' -format UDZO NuvioGPUI.dmg`.
Notarization and stapling require a separate operator-approved process and are not run
by these tools. macOS construction, signing, install, runtime linking, and URL events
were **not** tested here.

## Portable packaging tests

`PYTHONDONTWRITEBYTECODE=1 python3 apps/desktop-gpui/tools/package-native/test_package.py`
runs synthetic tests without installation or network access. No GitHub Actions,
publishing, signing, notarization, or external service calls are part of this milestone.

### Optional engine binaries

The packaging tools above do not bundle torrent or Usenet engines. The app probes for the
vetted sidecar `nuvio-usenet` (`nuvio-usenet.exe` on Windows) and optional torrent runtime
`libnuvio_engine.so`, `libnuvio_engine.dylib`, or `nuvio_engine.dll` next to the executable
or in a sibling `binaries/` directory. macOS additionally checks the bundle's
`Contents/Resources/binaries` and `Contents/Resources` for Usenet. Do not copy entire sets
of host binaries or credentials into the bundle. Debug-only `NUVIO_USENET_ENGINE` allows an
explicit absolute fixture path; it is not a shipping install or a runtime dependency.

Aligning subtitles by speech needs the libraries of sherpa-onnx 1.13.8 in a folder `audiosync-runtime` next to the
executable: `sherpa-onnx-c-api.dll`, `onnxruntime.dll` and `onnxruntime_providers_shared.dll` on Windows, the same
libraries as `.so` files on Linux. Without them the settings say so, and the other ways to align still work.


### Frozen Linux M4 audit

A local optimized build produced a 77,985,912-byte x86-64 executable, SHA-256 `a06efae978dd43189a728df75d872b7f5fb20ca8b997059dde545ba64ee6ec55`. The locally staged, protocol-enabled amd64 Debian package was 17,482,872 bytes, SHA-256 `6d026162cdc8ad04b4110963ab729bf431434c43a98cc1c5d5885497ede75377`, requiring glibc >= 2.39 and the listed runtime libraries including libmpv2. The package was extracted into a disposable tree and desktop entries validated; the installed-layout binary exactly matched the build, returned help including `--open-uri`, and exited 1 when no X11/Wayland display was present without creating app data. This is not a successful no-argument graphical startup on a real desktop.

Optional isolated `dpkg --unpack` could not apply file ownership inside the host’s temporary user namespace. Full package-manager install/remove, protocol registration/delivery, and a real compositor run remain unverified. No system package or user configuration was modified, no release was published, and no CI was used.

## M9 optimized Linux package

The M9 release-mode executable was 89,262,904 bytes; its locally built amd64 Debian package was 19,436,940 bytes and declares glibc ≥2.39. The local package smoke validated the exact extracted executable, desktop and dependency metadata, isolated help, and a clean, nonzero no-display startup without writing personal profile data. [Hashes, declared dependencies, exact scope](m9-linux-package.json). No real display launch, installed package, hardware playback, signing or external distribution was verified by this run.

## Local Windows and macOS startup acceptance

Use a fresh disposable local console user named `nuvio-smoke-<1–6 lowercase
letters or digits>`, on a disconnected VM or machine. Do not reconnect or
enter credentials during the run. Supply a trusted existing installed
artifact. The probes perform no installation, signing, upload or download,
and refuse existing Nuvio storage or redirected standard account paths.
Restore the disposable snapshot to repeat.

```powershell
.\apps\desktop-gpui\tools\package-native\smoke-windows.ps1 -Executable 'C:\absolute\nuvio-gpui.exe' -TestAccount nuvio-smoke-win -DisposableOffline
```

```sh
sh apps/desktop-gpui/tools/package-native/smoke-macos.sh '/Applications/Nuvio GPUI.app' nuvio-smoke-mac --disposable-offline
```

Windows uses the actual local SID and OS known folders. macOS requires
a verified local home and a private login Keychain, as both the default
and only search entry. Neither platform accepts fake home paths.
Both check help, invalid-option exit, no-argument process survival, and
a fresh SQLite header. Evidence stays in the disposable home. Record
installer results, visual window state, advancing local decoded frame,
GPU/backend evidence, and uninstall behavior independently on each real OS.
No real Windows/macOS runtime was verified. The portable synthetic
supervisor tests can be run with `sh apps/desktop-gpui/tools/package-native/test-smoke-process.sh`.

The separate Linux native offscreen startup fixture starts from empty argument
parsing and the shipping window entrypoint, with a test-only disposable
profile database instead of OS storage. It checks the Starting and local Home
routes, selected local profile, no playback connection, and main-window
removal; it emits `default-argv-local-home-native.png`. A second test
forces window initialization to fail in the synthetic platform and exercises
the shipping nonzero exit-status/quit handler before the storage factory can
run. These tests are not evidence of installed-program startup on a real
desktop or successful decoding on an OS or physical GPU.
