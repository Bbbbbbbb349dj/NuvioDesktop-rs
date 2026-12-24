# Installer configuration review (proposal, M4)

> Historical notes for the retired desktop client. See the [GPUI build guide](../apps/desktop-gpui/README.md) for the current app.

Static review only: no installer was built, published, run or installed on
this machine. Linux packaging belongs to the other contributor and is excluded.

## Port configuration today

- `apps/desktop/src-tauri/tauri.conf.json`: product `Nuvio-rs`, identifier
  `com.nuvio.desktoprs`, `bundle.active = true`, `bundle.targets = ["nsis"]`;
  resources include `player-ui/`, `player-ui-fonts/`, `licenses/` and
  `controller/audio/`; no `bundle.windows.nsis`/`wix` options, no file
  associations, no updater artifacts.
- `tauri.windows.conf.json`: adds only the sherpa-onnx/onnxruntime DLL resources.
- `tauri.macos.conf.json`: currently only registers the Tauri deep-link plugin
  schemes `nuvio` and `stremio`.
- `Cargo.toml` includes `tauri-plugin-single-instance` and
  `tauri-plugin-deep-link`; `main.rs` installs both plugins and forwards launch
  URLs through `deep_links.rs`. Capabilities grant only `core:default`.
- No autostart/login-item plugin, no Tauri updater plugin, no MSI/WiX or DMG
  bundle configuration, and no release workflow/signing secrets in the port.

## Upstream packaging at `9419c682c`

- `composeApp/build.gradle.kts` (`nativeDistributions`, lines ~1448-1520):
  formats `Dmg`, `Msi`, `Deb`, `Rpm`, `AppImage`; package name `Nuvio`;
  vendor `Nuvio Media`.
- macOS: bundle id `com.nuvio.media.desktop`, icon `.icns`,
  `CFBundleURLTypes` declaring `nuvio` and `stremio`, optional signing and
  notarization.
- Windows: MSI with `upgradeUuid`, `shortcut = true`, `menu = true`,
  `menuGroup = "Nuvio"`; `--win-shortcut-prompt` is passed to installer tasks.
- Linux: icon, deb/rpm maintainer, `shortcut = true`, menu group `Nuvio`,
  category `AudioVideo` (out of scope here).
- `.github/workflows/desktop-release.yml` and
  `scripts/build-macos-release-dmgs.sh` handle signed/notarized DMGs.

## What the port's bundles would register

### Windows NSIS (current configured target)

- Tauri NSIS default is a per-user install with an uninstall entry and a Start
  Menu shortcut (plus the template's usual desktop shortcut behavior; inspect
  the built `.exe` before shipping to confirm exact shortcuts).
- No file associations, no URL scheme/protocol handlers on Windows (the port has
  no `plugins.deep-link.desktop.schemes` in the shared/Windows config), no
  autostart/Run key, no services, shell extensions or firewall rules, and no
  updater feed. WebView2 uses Tauri's default bootstrapper behavior.
- Build/verify a local NSIS installer only when needed and never run it here;
  the repo currently does not build or publish one.

### Windows MSI

- Not configured and not produced (targets are NSIS only). If added for parity
  with upstream, it would need a WiX configuration, a stable upgrade UUID,
  shortcut/menu naming and an explicit per-user vs per-machine decision.

### macOS DMG / app bundle

- No DMG target or signing/notarization configuration exists in the port yet.
  If enabled, the app bundle would use `com.nuvio.desktoprs` and `icon.icns`;
  the Tauri deep-link plugin would emit `CFBundleURLTypes` for **both**
  `nuvio` and `stremio` because `tauri.macos.conf.json` declares them, so
  installing it would register both URL handlers in LaunchServices.
- No file associations, no login item/LaunchAgent, no package scripts; signing
  and notarization would need the port's own credentials (never upstream's).

## Decisions / flags for the user

1. **URL schemes `nuvio://` and `stremio://`:** the current macOS config
   registers both, matching upstream's `CFBundleURLTypes` but conflicting with
   the project rule to never register link handlers; `stremio://` would also
   compete with the Stremio app. Recommendation: remove both schemes from
   `tauri.macos.conf.json` (and do not add them on Windows) until the user
   explicitly decides. Keep `deep_links.rs` only for CLI/launch arguments if
   desired.
2. **File associations:** none currently and none upstream; keep none unless a
   product decision adds them.
3. **Shortcuts/autostart:** NSIS Start Menu shortcut is expected; decide
   desktop shortcut and Start Menu folder naming (upstream uses `Nuvio` and
   enables shortcut/menu). No autostart/login item is needed or configured in
   either project.
4. **Packaging/signing:** enabling DMG/MSI or release artifacts is a separate
   user decision; the port has no own signing/notarization credentials yet and
   must never reuse upstream's.
