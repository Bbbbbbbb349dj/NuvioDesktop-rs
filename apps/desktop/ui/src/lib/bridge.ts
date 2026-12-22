// Typed wrappers around the Tauri IPC surface of apps/desktop/src-tauri.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { streamInfoLabels } from "./streamInfoLabels";
import { t } from "./i18n.svelte";
import { currentPlayerControlsTheme } from "./playerControlsTheme";

export type Platform = "windows" | "macos" | "linux";
export type DecoderPriority = "hardwareOnly" | "auto" | "software";
export type ResizeMode = "fit" | "fill" | "zoom" | "stretch";

export interface PlayerOpenRequest {
  source: string;
  title?: string;
  headers?: [string, string][];
  decoderPriority: DecoderPriority;
  rtxSuperResolution: boolean;
  rtxHdr: boolean;
  startPositionMs?: number;
  sourceAudioUrl?: string | null;
  streamInfoLabels?: Record<string, string> | null;
  pipLabel?: string;
  lockLabel?: string;
  unlockLabel?: string;
  theme?: Record<string, unknown>;
}

export interface PlayerOpenResponse {
  session: number;
  createMs: number;
  controlsUrl: string;
}

export type PlayerEvent =
  | { type: "control"; name: string; value: number }
  | { type: "log"; prefix: string; level: number; text: string }
  | { type: "playbackState"; paused: boolean; loading: boolean; ended: boolean }
  | { type: "tracksChanged"; audioTracks: MpvTrack[]; subtitleTracks: MpvTrack[] };

export interface MpvTrack {
  index: number;
  id: string;
  label: string;
  language: string;
  codec: string;
  selected: boolean;
  forced: boolean;
}

export interface PlayerEventPayload {
  session: number;
  event: PlayerEvent;
}

export interface PlayerStatePayload {
  session: number;
  open: boolean;
  fullscreen: boolean;
  inPip: boolean;
  reason: string;
  closeMs: number | null;
}

export interface LocatedFile {
  path: string;
  source: string;
}

export interface NativeLibraryStatus {
  fileName: string;
  located: LocatedFile | null;
  loaded: boolean;
  detail: string | null;
}

export interface Diagnostics {
  platform: Platform;
  arch: string;
  appVersion: string;
  libmpv: NativeLibraryStatus;
  nuvioEngine: NativeLibraryStatus;
  playerUiDir: string | null;
  playerUiUpstreamSha: string | null;
  controlsUrl: string | null;
  appDataDir: string | null;
  playerWebviewDataDir: string | null;
  playerActive: boolean;
  fullscreen: boolean;
  displaySleepInhibited: boolean;
}

export interface PlatformInfo {
  platform: Platform;
  arch: string;
  appDataDir: string | null;
}

export type PlayerCommand =
  | { type: "setPaused"; paused: boolean }
  | { type: "seekTo"; positionMs: number }
  | { type: "seekBy"; offsetMs: number }
  | { type: "setSpeed"; speed: number }
  | { type: "setVolume"; level: number }
  | { type: "adjustVolume"; delta: number }
  | { type: "setResizeMode"; mode: ResizeMode }
  | { type: "selectAudioTrack"; trackId: number }
  | { type: "selectSubtitleTrack"; trackId: number }
  | { type: "addSubtitleUrl"; url: string }
  | { type: "clearExternalSubtitles"; selectTrackId: number | null }
  | { type: "setSubtitleVisible"; visible: boolean }
  | { type: "setSubtitleDelayMs"; delayMs: number }
  | { type: "requestFocus" }
  | { type: "snapshot" }
  | { type: "getProperty"; name: string };

export const isTauri = (): boolean => "__TAURI_INTERNALS__" in window;

export const getPlatformInfo = () => invoke<PlatformInfo>("get_platform_info");
export const playerOpen = (request: PlayerOpenRequest) =>
  invoke<PlayerOpenResponse>("player_open", {
    request: {
      ...request,
      streamInfoLabels: request.streamInfoLabels ?? streamInfoLabels(),
      pipWindowTitle: t("compose_player_pip_window_title"),
      pipLabel: request.pipLabel ?? t("compose_player_picture_in_picture"),
      lockLabel: request.lockLabel ?? t("compose_player_lock_controls"),
      unlockLabel: request.unlockLabel ?? t("compose_player_unlock_controls"),
      theme: request.theme ?? currentPlayerControlsTheme(),
    },
  });
export const playerClose = () => invoke<boolean>("player_close");
export const playerExitPip = () => invoke<void>("player_exit_pip");
export const playerCommand = (command: PlayerCommand) => invoke<unknown>("player_command", { command });
export const playerPushControls = (controls: Record<string, unknown>) =>
  invoke<void>("player_push_controls", { controls });
export const playerToggleFullscreen = () => invoke<void>("player_toggle_fullscreen");
export const playerFullscreenGet = () => invoke<boolean>("player_fullscreen_get");
export const playerDiagnostics = () => invoke<Diagnostics>("player_diagnostics");

export const onPlayerEvent = (callback: (payload: PlayerEventPayload) => void): Promise<UnlistenFn> =>
  listen<PlayerEventPayload>("player://event", (event) => callback(event.payload));

export const onPlayerState = (callback: (payload: PlayerStatePayload) => void): Promise<UnlistenFn> =>
  listen<PlayerStatePayload>("player://state", (event) => callback(event.payload));
