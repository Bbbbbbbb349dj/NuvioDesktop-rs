# Native installers

Use the [native packaging guide](gpui/native-packaging/README.md) for the commands,
required runtime files and platform checks. The packager takes an already built
executable and writes to a new output directory.

## Windows

The manual [Windows installer workflow](../.github/workflows/windows-installer.yml)
builds an x64 installer. Choose `dist` for the optimized build or `release` for a
quicker test. The `account` option enables the operator's public client settings.
Turn it off for a local profile only.

The job checks the compiled shaders, GUI subsystem and redirected command-line
output. It then installs, updates and removes the app on the runner. The installer
and `SHA256SUMS` are available as workflow artifacts for seven days. The separate
[account development executable](gpui/windows-build-variants.md) lacks the complete
installer payload.

## Linux and macOS

- [Debian packages](gpui/native-packaging/README.md#debian-linux) declare system
  dependencies including libmpv. Compare the extracted executable with the build input.
- [macOS bundles](gpui/native-packaging/README.md#macos-app-and-disk-image) need
  platform-specific runtime, signing and notarization checks.

## Before distribution

Record the source commit, host, architecture, build options and package hash.
Verify the publisher and platform signature independently. Run the
[desktop checks](testing.md) on a clean host with the intended package.
Building a package leaves publication and [release discovery](updater.md) separate.
