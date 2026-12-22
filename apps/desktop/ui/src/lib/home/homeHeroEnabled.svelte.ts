/**
 * `homeCatalogSettingsUiState.heroEnabled` as `MainTabsDestination` hands it to
 * `DesktopNavigationBar(isHeroEnabled = …)`: Home publishes it whenever its catalog settings
 * load or change. Upstream's default is on.
 */
export const homeHeroSetting = $state({ enabled: true });
