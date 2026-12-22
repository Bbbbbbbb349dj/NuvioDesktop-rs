// Mirrors `AppFeaturePolicy.desktop.kt` (`3bc13a527`), kept in sync with
// `nuvio_core::app_feature_policy::DESKTOP` by `tools/app-feature-policy.test.mjs`.
export type TrailerPlaybackMode = "IN_APP" | "EXTERNAL";

export const APP_FEATURE_POLICY = {
  pluginsEnabled: true,
  downloadsEnabled: true,
  notificationsEnabled: false,
  supportersContributorsPageEnabled: true,
  donationActionsEnabled: true,
  donationProgressEnabled: false,
  accountDeletionEnabled: false,
  personalMediaAddonCopyEnabled: false,
  p2pEnabled: true,
  usenetEnabled: true,
  externalPlayerSupported: true,
  trailerPlaybackMode: "IN_APP" as TrailerPlaybackMode,
  youTubeTrailerPlaybackEnabled: true,
  heroTrailerPlaybackSupported: true,
  inAppUpdaterEnabled: true,
  imdbRatingLogoEnabled: true,
  mediaPlaybackForegroundServiceEnabled: false,
  downloadForegroundServiceEnabled: false,
  customServerConnectionsEnabled: true,
} as const;
