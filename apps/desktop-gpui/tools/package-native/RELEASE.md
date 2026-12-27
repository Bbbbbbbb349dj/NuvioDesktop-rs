# Stage a GPUI release locally

This is not a publisher or updater. Use installers produced by the native
package command, for the current GPUI Cargo version. Package/sign notarized
release artifacts in an authorized platform environment first; this command
accepts local files, not signing credentials or remote URLs.

```sh
python3 apps/desktop-gpui/tools/package-native/stage_release.py \
  --output /existing/local-dir/gpui-release \
  /built/nuvio-gpui_0.1.0_amd64.deb
```

You can add native Windows and macOS packages to the same command or stage only
one platform. The output must not already exist. It contains unchanged installer
bytes, `SHA256SUMS`, and `gpui-release.json` (schema version, product/version,
platform, architecture, filename, length, SHA-256). This command checks filenames
and versions, not package contents, authenticity, publisher identity or platform
signatures. Checksums are for copy/inventory verification, not a trust root.
The JSON is local inventory, not an update feed. A run does not create tags, sign,
notarize, install, upload or invoke CI.

Release builds may set the compile-time value
`NUVIO_GPUI_RELEASE_PAGE=https://github.com/<operator>/nuvio-gpui-releases/releases`
after the operator has created and verified that separate GPUI-only channel.
Unset or invalid URLs leave update discovery unavailable.

**Check for updates** makes one user-initiated read-only request to the corresponding
public GitHub API repository (the ten most recent release records, no redirects,
credentials, periodic polling, or file downloads). It compares stable numeric versions
and reports a candidate only if the release lists an uploaded `gpui-release.json`
marker and an uploaded package with the exact native GPUI name for the current OS
and architecture. It excludes drafts, prereleases, and Tauri/unknown installer names.
GitHub metadata is not artifact or publisher signature verification. Native does not
read the staging manifest, hashes, executable payloads, or server-supplied action URLs.

**Open GPUI releases** opens the same approved separate page only on explicit click.
Operator responsibilities remain establishing the publisher repository, signing and
notarizing the platform packages, verification and deciding when public distribution
is appropriate. No automatic download, installation, or signature verification ships
with the GPUI discovery action.

## Release-reference audit

The checksum-verified installed 0.1.44-beta desktop package contains
AppUpdaterRepository.getLatestChannelUpdate (which uses the GitHub release
API), ReleaseSelector, and AppUpdateAssetSelector, as well as native
download/install paths in AppUpdaterController and AppUpdaterPlatform.
Its channel enum exposes Stable, Beta, and All releases. The GPUI read-only
stable comparator is a scoped first step, not a claim that those installation
paths or prerelease-channel selection have been reproduced. The audit inspected
the installed package offline; it did not contact any repository.

### Offline Windows SDK shader export

See [the exact-source Windows shader export guide](windows-shaders/README.md) for transferring all 16 release shader objects from an already trusted Windows SDK installation. Verification does not link or launch the Windows app.

### Application icons

The package icons in `apps/desktop-gpui/assets/icons` come from
[Nuvio Desktop's desktop resources](https://github.com/NuvioMedia/NuvioDesktop/tree/56d73f7dffe1306def8b8444b5c04adfa4062dbc/composeApp/src/desktopMain/resources/icons).
Use `app-icon-original-transparent.ico` for Windows,
`nuvio-app-icon-transparent.icns` for macOS and the original transparent PNG
scaled to 512 × 512 for Linux. Rebuild the Windows executable after icon
changes. GPUI loads icon resource 1 from the executable, while NSIS reads
the ICO separately at packaging time.
