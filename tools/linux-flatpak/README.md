# Nuvio-rs Flatpak (private x86-64 test bundle)

This recipe repackages **this checkout's own** Tauri amd64 Debian package, not an installed copy.
It never runs maintainer scripts, uploads a release, contacts a public repository with the app
payload, or installs the app. It stages the executable, Tauri assets, notices, controller audio,
launcher and icon. The resources stay next to the executable at `../lib/Nuvio-rs`, where Tauri
looks for them. The full build compiles libmpv and media dependencies inside the GNOME 51 SDK.
It does not copy Ubuntu system libraries into the sandbox.

## Build and check

Start with a trusted `.deb` built from the same commit, preferably on Ubuntu 24.04 x86-64.
The following commands run from the repo root. The first check needs no Flatpak runtime,
SDK or network once the tools are installed.

```bash
sudo apt-get install flatpak flatpak-builder desktop-file-utils binutils git
deb=target/release/bundle/deb/Nuvio-rs_0.1.0_amd64.deb  # adjust for version/CARGO_TARGET_DIR
bash tools/linux-flatpak/build.sh --check "$deb"
```

For a complete build use a Linux host with working unprivileged user namespaces and several GB
of free disk space. Use a disk-backed `TMPDIR` if `/tmp` is small. Only add the Flathub runtime
remote if it is not already configured for your user:

```bash
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user --noninteractive -y flathub org.gnome.Platform//51 org.gnome.Sdk//51
bash tools/linux-flatpak/build.sh "$deb" "$PWD/Nuvio-rs-x86_64.flatpak"
```

The build downloads the pinned source dependencies, compiles them in a sandbox, and checks for
unresolved shared libraries in the SDK. It emits an unsigned local bundle on the `test` branch
and, next to it, `Nuvio-rs-x86_64.Sources.flatpak` (`flatpak-builder --bundle-sources`: the
`com.nuvio.desktoprs.Sources` runtime with the exact sources of libmpv, FFmpeg, libass and
libplacebo it built), and prints both SHA-256 sums. It does not configure an update feed. Do not
commit either bundle.

Whoever receives the app bundle also gets the Sources bundle, plus the app's own corresponding
source from the *Linux desktop* package artifact of the same commit: `nuvio-desktop-src.tar.gz`
and `nuvio-desktop-vendor.tar.gz` (the Rust crates). These are GPL obligations (mpv, FFmpeg with
GPL components, and the app itself), not optional extras.

## Test on a clean desktop

On the target machine install `org.gnome.Platform//51` from Flathub (no SDK needed).
Verify the bundle hash with the builder before installation.

```bash
sha256sum Nuvio-rs-x86_64.flatpak
flatpak install --user ./Nuvio-rs-x86_64.flatpak
flatpak info --user --show-permissions com.nuvio.desktoprs//test
flatpak run --user com.nuvio.desktoprs//test
```

Check the actual sandbox, not just the SDK build: start a second instance, open a supported deep
link, play a local test clip selected through the portal or a controlled test stream, verify
picture, sound, subtitles, seek, overlay, fullscreen, MPRIS, sleep inhibitor and teardown on
Wayland and X11. Verify that restarting retains the profile and that the native installation's
data is unaffected. Remove the test build with `flatpak uninstall --user com.nuvio.desktoprs//test`.

## Boundaries

- The manifest grants network, desktop display, accelerated rendering, PulseAudio and the specific
  D-Bus names for media controls, sleep inhibition and the Secret Service (the keyring that holds
  the session token; sign-in needs a running keyring such as gnome-keyring or KWallet). It
  deliberately avoids host/home mounts, all-device access, unfiltered D-Bus and host command
  execution. Gamepad input, Discord IPC,
  external players and host paths may be unavailable; use the native package when needed.
- The bundle includes the optional native runtimes, as the official Linux app does: the P2P
  engine of the Compose reference (`libnuvio_engine.so`, NuvioEngine 0.1.9, API 3) in
  `/app/lib/Nuvio-rs/binaries/` and the sherpa-onnx 1.13.8 libraries for AudioSync word
  recognition in `/app/lib/Nuvio-rs/audiosync-runtime/`. The manifest downloads both with the
  same SHA-256 pins as `tools/linux-deb-add-runtimes.sh`, and the Sources bundle carries them.
  They need no extra permission. A host library path is not a sandbox path.
- Version selection follows the [Tauri Flatpak guide](https://v2.tauri.app/distribute/flatpak/)
  and [Celluloid's GNOME 51 media stack](https://github.com/flathub/io.github.celluloid_player.Celluloid/blob/89ffc7cf3c5da6393de907edd058f95200e67603/io.github.celluloid_player.Celluloid.yaml).
  The manifest uses upstream source archives with hashes and a pinned libplacebo commit. Review
  these pins for security updates. Before redistributing, review all third-party licensing,
  notices and codec restrictions; corresponding source is covered by the Sources bundle and the
  source and vendor archives above. This is not a Flathub submission.
