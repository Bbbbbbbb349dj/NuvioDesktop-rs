// `installDesktopAppFullscreenShortcuts` (`DesktopAppFullscreen.kt:267-290`, installed for the main
// window in `Main.kt:203`): F11, and Cmd+Ctrl+F on macOS, toggle the window's borderless
// fullscreen from anywhere in the app. The player's own window handles the same keys itself
// (`player_bridge.cpp` accelerator / window procedure, `controls.js`).

export interface FullscreenShortcutEvent {
  type: string;
  code: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  defaultPrevented: boolean;
}

/** `KeyEvent.isDesktopAppFullscreenShortcut` on a key press. */
export function isDesktopAppFullscreenShortcut(event: FullscreenShortcutEvent): boolean {
  if (event.type !== "keydown") return false;
  if (event.code === "F11") return true;
  if (event.code !== "KeyF") return false;
  return event.metaKey && event.ctrlKey && !event.altKey;
}

/**
 * Listens on the window in the bubble phase, so a surface that handles F11 itself first (the
 * in-app trailer player cancels it in the capture phase) keeps it, as it does upstream where the
 * trailer's own native player window takes the key.
 */
export function installDesktopAppFullscreenShortcut(toggle: () => void): () => void {
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.defaultPrevented || !isDesktopAppFullscreenShortcut(event)) return;
    event.preventDefault();
    toggle();
  };
  window.addEventListener("keydown", onKeyDown);
  return () => window.removeEventListener("keydown", onKeyDown);
}
