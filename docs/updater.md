# Checking for updates

GPUI offers manual release discovery in **Settings → About** when the build
includes a valid `NUVIO_GPUI_RELEASE_PAGE`. The accepted form is
`https://github.com/<operator>/nuvio-gpui-releases/releases`. An unset or
invalid value hides both release actions.

**Check for updates** reads the ten most recent release records. It looks for a
stable version with the GPUI release marker and a package for this platform
and architecture. **Open GPUI releases** opens the configured page in a browser.

The app leaves download, publisher verification and installation to the user.
The release marker and filenames alone cannot establish that a package is trusted.

- [Release discovery implementation and tests](../apps/desktop-gpui/src/desktop/release_check.rs)
- [Staging files for a release](../apps/desktop-gpui/tools/package-native/RELEASE.md)
