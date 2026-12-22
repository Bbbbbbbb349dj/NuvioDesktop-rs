import type { ExternalPlayerApp, PlayerSettings } from "./api";

/**
 * `PlayerSettingsRepository` on desktop (`PlayerSettingsRepository.kt:396-403,1505-1519` @
 * 9419c682c): the stored values as the settings screens show them. A stored player that is not
 * installed turns the preference off and falls back to the first installed player, and "Forward
 * subtitles" counts only while that player takes playback options. Nothing here is stored: every
 * setter writes only its own value over the stored settings.
 */
export function effectivePlayerSettings(
  stored: PlayerSettings,
  installed: ExternalPlayerApp[],
): PlayerSettings & { externalPlayerApp: ExternalPlayerApp | null } {
  const selected = installed.find((player) => player.id === stored.externalPlayerId) ?? null;
  const app = selected ?? installed[0] ?? null;
  return {
    ...stored,
    externalPlayerEnabled: stored.externalPlayerEnabled && selected !== null,
    externalPlayerId: app?.id ?? null,
    externalPlayerApp: app,
    externalPlayerForwardSubtitles: stored.externalPlayerForwardSubtitles && app?.supportsPlaybackOptions !== false,
  };
}
