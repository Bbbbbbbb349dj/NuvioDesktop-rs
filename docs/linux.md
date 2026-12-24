# Linux desktop

> Historical notes for the retired desktop client. See the [GPUI build guide](../apps/desktop-gpui/README.md) for the current app.

This is the Linux port of the Rust desktop app. The app and its Svelte shell run on
Linux directly. Playback stays inside the same window and uses the existing player HUD,
not an external mpv process, Wine, or a separately hosted browser.

## Install the test build

Use the **nuvio-linux-amd64** artifact from a successful *Linux desktop* workflow
on this branch. Download it while signed in to GitHub and extract the ZIP first. The
bundle contains the x86-64 Debian package, its corresponding source (`nuvio-desktop-src.tar.gz`,
the repository at that commit, and `nuvio-desktop-vendor.tar.gz`, the Rust crates linked into the
app) and SHA-256 sums. Extract both archives into the same folder: the vendor archive's
`.cargo/config.toml` points Cargo at its `vendor/` folder, so the Rust workspace builds with
`--offline --locked` (the web UI's npm packages are pinned by `pnpm-lock.yaml`). Pass both
archives on whenever you pass on the package.

```bash
sha256sum -c SHA256SUMS
sudo apt install ./Nuvio-rs_*_amd64.deb
nuvio-desktop
```

The test package targets **Ubuntu 24.04 x86-64**. Use APT, not bare `dpkg -i`, to
resolve the WebKitGTK, multimedia, controller and libmpv dependencies. Run as your
normal desktop user. The desktop entry is **Nuvio-rs**. It advertises `nuvio:` and
`stremio:` links; set the preferred handler in your desktop settings if multiple apps
handle those schemes. Launching another instance forwards the link to the current
window. The apt package name for removal is `nuvio-rs`.

File pickers (the custom external player and subtitle font dialogs) require an XDG
desktop portal backend such as `xdg-desktop-portal-gtk`, or `zenity` as a fallback.
The `.deb` recommends `xdg-desktop-portal-gtk | zenity`; on minimal window managers
install one of them to make the pickers work.

This is a branch test artifact, not a signed release or an update channel. The package
version follows the repository, so check the workflow commit, not just the filename.
Build natively on other distributions rather than assuming a binary built on a newer
glibc will run on an older one. A separate [local Flatpak recipe](../tools/linux-flatpak/README.md)
is included; a successful manifest check does **not** certify a complete SDK build.

## Build from a checkout

Use recent stable Rust (edition 2024), Node.js 24 and pnpm 10. From the repository root,
on Debian 13 or Ubuntu 24.04:

```bash
sudo apt update
sudo apt install build-essential pkg-config cmake libssl-dev libxdo-dev \
  libgtk-3-dev libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev \
  libasound2-dev libudev-dev libepoxy-dev libmpv-dev libgl1-mesa-dri \
  gstreamer1.0-plugins-good gstreamer1.0-libav libglib2.0-bin xdg-utils patchelf
pnpm --dir apps/desktop install --frozen-lockfile
pnpm --dir apps/desktop tauri build --ci --bundles deb -- --locked
```

Output: `target/release/bundle/deb/*.deb`, relative to `CARGO_TARGET_DIR` if set.
The workflow uses two build jobs, disables release LTO and sets 16 codegen units on
memory-constrained runners. For development, run `pnpm --dir apps/desktop tauri dev`.
To test a local file without a service account, close any existing instance and run:

```bash
NUVIO_RS_AUTOPLAY="$HOME/Videos/sample.mkv" pnpm --dir apps/desktop tauri dev
```

The autoplay hook is debug-only. Do not put secrets or private playback URLs in logs.
The same configuration rules as on Windows apply to accounts and other services. An
unconfigured build starts in local mode, not against production accounts. Data is
isolated under `$XDG_CONFIG_HOME/nuvio-rs` (default `~/.config/nuvio-rs`), and player
shader caches go under `$XDG_CACHE_HOME/nuvio-rs`. No Windows DLLs are needed.

## Playback and desktop integration

- GTK handles X11 or native Wayland. The libmpv render API uses GtkGLArea for
  OpenGL at native GTK scale. Detached picture-in-picture copies the PiP-sized
  frame across GTK 3 window contexts without reloading the stream. The ordinary
  player uses direct GPU composition. The worker-driven software fallback limits its frame
  buffer to a 1080p pixel budget, keeps the aspect ratio and scales with Cairo.
  The overlay uses a separate
  ephemeral WebKitGTK view restricted to the local player page. Navigation,
  playback state, subtitles and chapter actions use the existing bridge.
- **Space** pauses or resumes. **F11** toggles fullscreen. **P** switches to
  picture-in-picture. **Escape** leaves the current mode or closes playback.
  Window managers decide whether to honor PiP placement, always-on-top, aspect hints
  and drag/resize gestures. This matters especially on Wayland; compositor shortcuts
  can be used to position a window where those requests aren't supported.
- MPRIS on the session D-Bus accepts Play, Pause, PlayPause and Stop. Metadata
  uses the display title, not a raw stream URL or local filename. Sleep inhibition
  follows playback like upstream: the app holds both `org.freedesktop.ScreenSaver` and
  `org.gnome.SessionManager` inhibitors when available, plus `systemd-inhibit
  --what=idle:sleep`. With no suitable session service the app can still play media.
- The HUD hides its PiP button on Linux, as upstream does (audit PIP-05); **P** still
  opens picture-in-picture. Showing the button would be a deliberate deviation.
- Local mpv and VLC are optional external players. Controller input uses gilrs
  and the current user's evdev device permissions. Discord integration depends on a
  reachable local IPC socket. Do not run the app as root to enable input devices.
- The shell uses the Linux image URI scheme, avoids expensive backdrop blur, and
  does not expose Windows-only RTX controls. WebKit trailer codec support depends
  on the installed GStreamer plugins; the main player decodes with libmpv.

### If the picture or sound is wrong

Try **one change at a time** from a terminal with the existing app closed:

```bash
# Isolate a GPU/video-output issue:
NUVIO_RS_SOFTWARE_RENDER=1 NUVIO_MPV_HWDEC=no nuvio-desktop
# Isolate a WebKit renderer issue on a problematic Wayland/driver combination:
WEBKIT_DISABLE_DMABUF_RENDERER=1 nuvio-desktop
# Compare X11 (or XWayland if available) and native Wayland:
GDK_BACKEND=x11 nuvio-desktop
GDK_BACKEND=wayland nuvio-desktop
```

These are per-launch overrides, not requirements. Software playback can use more CPU.
When the app explicitly requests software decoding it takes precedence over
`NUVIO_MPV_HWDEC`. To select an audio device set `NUVIO_MPV_AUDIO_DEVICE` to an mpv
device name. The system loader looks for `libmpv.so.2` or `libmpv.so`. Debug builds
(`tauri dev`, `cargo test`) can load a specific trusted installation with
`NUVIO_LIBMPV_PATH=/absolute/path/to/libmpv.so.2`; release builds ignore it, like on
Windows and macOS (security fix RSEC-03: a stray or planted variable must never load a
library into the app).

## Optional native engines

The package does not automatically ship or install third-party P2P or speech-recognition
runtimes. Regular playback and the baseline voice-activity detector do not require them.
The UI shows the unavailable capability rather than requesting Windows binaries. Only
install or point at trusted, native, architecture-matching libraries: loading a shared
object runs code as your user.

Release builds look for these runtimes only in the app's own folders (the resource folder,
`/usr/lib/Nuvio-rs/` in the Debian package, and the executable's folder). The environment
variables below are read by debug builds only (RSEC-03, same rule as `NUVIO_LIBMPV_PATH`).

| Feature | Runtime tested on Debian x86-64 | Release build | Debug build |
| --- | --- | --- | --- |
| P2P | NuvioEngine 0.1.9, API 3 | `libnuvio_engine.so` in the app's `binaries/` folder (or next to it). | `NUVIO_ENGINE_PATH` = absolute UTF-8 path to `libnuvio_engine.so`. |
| Word recognition for AudioSync | sherpa-onnx v1.13.8 Linux x64 shared no-TTS | `libsherpa-onnx-c-api.so`, `libonnxruntime.so` and their versioned targets in the app's `audiosync-runtime/` folder. | `NUVIO_SHERPA_RUNTIME_DIR` = the extracted absolute `lib/` directory. |

The recognition model is separate from the runtime.

Reference builds used for local tests, not automatic downloads:

- [Engine at the Compose reference](https://github.com/NuvioMedia/NuvioDesktop/blob/9419c682c8287af87ab245f067fd972ee87067ad/composeApp/src/desktopMain/native/linux/engine/libnuvio_engine.so),
  library SHA-256 `5aafc4cd8bbe862444a175b77d0cc4ef2bd99583069034d35870cfa6ccf8dedf`.
- [Sherpa Linux shared runtime](https://github.com/k2-fsa/sherpa-onnx/releases/tag/v1.13.8),
  `sherpa-onnx-v1.13.8-linux-x64-shared-no-tts-lib.tar.bz2`,
  archive SHA-256 `bf2d998c8b07012cd5098f3b92673bc1333fd9b927767d7cb664be8190d8bc0b`.

## Verification

```bash
pnpm --dir apps/desktop check
pnpm --dir apps/desktop build
node --test tools/*.test.mjs
cargo test --locked --workspace
```

[Linux desktop CI](../.github/workflows/linux.yml) runs on pushes to `feat/linux-port` and
by manual dispatch, not on every push to `main`. It uses an offline WebKitGTK fixture for
sign-in, profile selection and Settings keyboard navigation. It also runs the native app
with an isolated home and a synthetic FFmpeg video. The desktop tests check actual
playback, play/pause, and the seek bar, clock and controls in the rendered pixels when
entering and leaving fullscreen on X11 (OpenGL and Cairo) and nested Weston (Wayland).
They also check MPRIS, X11 picture-in-picture, teardown, an external mpv socket and the
unpacked release shell. No physical GPU is used.

See the two `linux-*-screens` artifacts for screenshots and logs. The colour bars are
intentional test footage; full-display captures include Openbox or Weston decorations.
Images ending in `-player.png` crop the same capture to the player viewport. The
scripts drive a dedicated test display; **do not run them against your everyday desktop**.

Test scope is not a claim of hardware or service parity. Before shipping, check a real
X11 and Wayland session, HiDPI and multiple monitors, GPU decoding and frame pacing (including direct VA-API interop, which is not guaranteed),
physical audio output and controllers, the desktop's sleep policy, paired Discord,
real account flows, peer streaming and end-to-end speech-assisted sync. Do not treat
a synthetic clip, ABI probe or mock account as validation of those paths.
