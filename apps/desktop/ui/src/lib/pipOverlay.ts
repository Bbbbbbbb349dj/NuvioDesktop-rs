/** The part of `player://state` that decides what the app window shows behind the native player. */
export interface NativePlayerState {
  open: boolean;
  inPip: boolean;
}

/**
 * Whether the player screen is on, from a `player://state` payload. A replaced session stays on it:
 * upstream swaps the source inside the same `PlayerScreen`, and the host always follows "replaced"
 * with "opened" or "open-failed".
 */
export function nativePlayerState(payload: {
  open: boolean;
  inPip?: boolean;
  reason?: string;
}): NativePlayerState {
  const open = payload.open || payload.reason === "replaced";
  return { open, inPip: open && Boolean(payload.inPip) };
}

/** `PlayerEngine.desktop.kt:355-409`: placeholder replaces the player while PiP is active. */
export function pipPlaceholderVisible(open: boolean, inPip: boolean): boolean {
  return open && inPip;
}

/**
 * `PlayerScreen` fills its route with black (`PlayerScreenContent.kt:158`,
 * `PlayerEngine.desktop.kt:361`). The native player is a transparent HUD over the video surface:
 * until mpv shows a frame, or when the source never gives one, the app page behind it shows
 * through (TST-35).
 */
export function playerBackdropVisible(open: boolean, inPip: boolean): boolean {
  return open && !inPip;
}
