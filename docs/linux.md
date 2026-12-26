# Linux desktop

The native GPUI app supports X11 and Wayland. Install Rust through rustup and
the system packages in the [desktop prerequisites](../apps/desktop-gpui/README.md#run).
Check that your display session has a working graphics driver and desktop portal.
Playback uses the system libmpv runtime.

## Build and run

Start at the repository root. Enter the app directory before running Cargo so
rustup uses the desktop toolchain and Cargo reads the desktop lockfile.

```sh
cd apps/desktop-gpui
cargo build --locked
cargo run --locked
```

To start the standalone player, run `cargo run --locked -- /path/to/video.mkv`
from the same directory. Use a disposable user account when testing persistent
settings or profiles.

## Verify a build

- Run `cargo test --locked --bin nuvio-gpui` for the desktop unit tests. The
  simulated services need loopback sockets.
- With FFmpeg and libmpv installed, run `bash tools/test-playback.sh` for
  generated clips, subtitle selection and decoder tests.
- Run `bash tools/verify-desktop.sh` for offscreen app journeys. These need a
  Vulkan adapter or software Vulkan and use temporary application data.
- For a real display check, run the [native checklist](testing.md) and record
  whether the session uses X11 or Wayland.

For Debian packages, follow [Linux packaging](gpui/native-packaging/README.md#debian-linux).
[Build Linux](../.github/workflows/linux-native.yml) builds a release binary.
Choose `deb`, `executable` or `both`. For a Debian build, the workflow checks the
package metadata, compares the extracted executable with the build and uses
that copy for window tests. With `verify` enabled, it checks playback, X11
startup, fullscreen, picture-in-picture, Settings, profiles and Wayland startup.
