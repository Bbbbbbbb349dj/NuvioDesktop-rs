/** `PlayerEngine.desktop.kt:355-409`: placeholder replaces the player while PiP is active. */
export function pipPlaceholderVisible(open: boolean, inPip: boolean): boolean {
  return open && inPip;
}
