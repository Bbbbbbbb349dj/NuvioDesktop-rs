# Updater design proposal (M4)

> Historical notes for the retired desktop client. See the [GPUI build guide](../apps/desktop-gpui/README.md) for the current app.

Status: proposal only. No release feed, signing key, tag, artifact or updater
implementation is published by this document.

## Current state

- The port is still pre-release (`0.1.0`, parity base `0.1.44-beta`).
- No updater backend, command, UI or Tauri updater plugin is implemented in the
  port. `AppFeaturePolicy` (`crates/nuvio-core/src/app_feature_policy.rs` and
  `apps/desktop/ui/src/lib/appFeaturePolicy.ts`) still mirrors upstream's
  `inAppUpdaterEnabled: true`, but nothing is wired to it yet.
- The port repository (`kernexshadow/NuvioDesktop-rs`) is private. The official
  NuvioDesktop repository, its releases and its signing/notarization
  credentials must never be used as this port's feed or trust root.

## Upstream behaviour at `9419c682c` (reference)

- `composeApp/src/desktopMain/kotlin/com/nuvio/app/features/updater/AppUpdaterPlatform.desktop.kt`
  sets `releaseSource` to `NuvioMedia/NuvioDesktop` (unauthenticated GitHub
  Releases, `includePrereleases = true`), picks assets by platform/architecture
  extensions (`.msi`/`.exe`, `.dmg`/`.pkg`, Linux package formats), downloads
  the asset, and installs it by launching the downloaded installer (`msiexec /i`
  for `.msi`, direct `.exe`, `open` for macOS/Linux helper) before exiting.
- `composeApp/src/commonMain/kotlin/com/nuvio/app/features/updater/AppUpdaterRepository.kt`
  calls `https://api.github.com/repos/{owner}/{repo}/releases/latest` or
  `releases?per_page=100/20` with only `Accept` and `User-Agent` headers. There
  is no auth token and no signature/checksum verification in that repository
  code.
- `UpdateChannel.kt` defines `stable`, `beta` and `all`; `ReleaseSelector.kt`,
  `AppUpdater.kt`, `AppUpdaterBanner.kt` and `UpdatePreferences.kt` implement
  channel selection, filtering, banners and ignored tags.
- Release artifacts are signed/notarized by the upstream release pipeline
  (`.github/workflows/desktop-release.yml`, `scripts/build-macos-release-dmgs.sh`),
  not by the updater repository code.

## Options for this port

### A. Keep the updater inert until there is a public channel (recommended now)

- Set `inAppUpdaterEnabled: false` in both the Rust and TS feature-policy
  mirrors and do not configure `bundle.createUpdaterArtifacts` or the Tauri
  updater plugin.
- Pros: zero credential/feed exposure, no private-repo authentication problem,
  matches the current pre-release status, no new distribution channel to
  maintain.
- Cons: users update manually; the UI must not advertise an update button.

### B. Separate public releases-only repository (recommended when public updates are wanted)

- Publish signed artifacts and release notes to a separate public
  releases-only repository owned by the port, while source stays in this
  private repository. The client reads that repository's GitHub Releases over
  the unauthenticated API, matching upstream's architecture.
- Pros: works without embedding a token; source privacy is preserved; the port
  controls its own feed, versioning and signing key; can enforce signed/checksum
  verification in the client (stronger than upstream's current code).
- Cons: needs a public release repository, its own signing key/notarization
  configuration and a workflow that publishes only release artifacts (never
  source) with a privacy review.

### C. Authenticated private feed

- Use a GitHub token/App or a small authenticated proxy to read releases from
  the private source repository.
- Rejected for a desktop client: embedding a long-lived token distributes a
  revocable secret to every user, while a proxy adds an online backend,
  availability and credential-management surface. If a private channel is ever
  needed, a device-bound signed feed with short-lived tokens would be required
  and is out of scope.

## Recommendation

1. Use **A now**: keep the updater inert behind
   `inAppUpdaterEnabled = false` until the port has a public release channel.
2. When public updates are desired, choose **B**: a separate public
   releases-only repository with the port's **own** signing key (never
   upstream's feed or key). Verify the artifact signature and checksum in the
   client before launching an installer; pin the public key in the release
   configuration and rotate it with a documented process.
3. Do not generate or commit any signing key as part of this proposal. The
   key-generation, public-repo creation and release workflow remain explicit
   user decisions.
