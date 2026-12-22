/**
 * `DesktopEscapeShortcut` (`DesktopEscapeShortcut.kt:17-46`): routes the desktop Escape shortcut
 * (and the controller B button) to the active back handler.
 *
 * The app registers one base handler (`PlatformEscapeShortcut(navigateBack)`,
 * `MainAppContent.kt:1418-1433`). On top of it, every enabled `PlatformBackHandler`
 * (`PlatformBackHandler.desktop.kt:16-44`) pushes a modal handler, so Escape first closes the
 * active dialog/sheet or leaves the current settings page before it reaches the app-level back.
 * Only the most recently pushed handler runs.
 */
export type BackHandler = () => void;

let baseHandler: BackHandler | null = null;
const modalHandlers: BackHandler[] = [];

/** `DesktopEscapeShortcut.register`. */
export function registerEscapeBase(handler: BackHandler): void {
  baseHandler = handler;
}

/** `DesktopEscapeShortcut.unregister`. */
export function unregisterEscapeBase(handler: BackHandler): void {
  if (baseHandler === handler) baseHandler = null;
}

/** `DesktopEscapeShortcut.push`: the most recently enabled handler wins. */
export function pushEscapeHandler(handler: BackHandler): void {
  popEscapeHandler(handler);
  modalHandlers.push(handler);
}

/** `DesktopEscapeShortcut.pop`. */
export function popEscapeHandler(handler: BackHandler): void {
  for (let index = modalHandlers.length - 1; index >= 0; index -= 1) {
    if (modalHandlers[index] === handler) modalHandlers.splice(index, 1);
  }
}

/** `DesktopEscapeShortcut.onBack`: the top modal handler, else the base handler. */
export function currentEscapeHandler(): BackHandler | null {
  return modalHandlers[modalHandlers.length - 1] ?? baseHandler;
}

/** `ESCAPE_DEBOUNCE_MS` (`DesktopKeyboardShortcutHost.kt:12`). */
export const ESCAPE_DEBOUNCE_MS = 300;

/**
 * The `DesktopKeyboardShortcutHost` Escape dispatcher (`DesktopKeyboardShortcutHost.kt:28-41`).
 * Installed on `window` in the capture phase so it sees Escape before any focused element, like
 * the AWT dispatcher that sits in front of Compose. Repeats inside the debounce window are
 * swallowed; the handler runs after the current key dispatch (`SwingUtilities.invokeLater`).
 */
export function createEscapeKeyListener(now: () => number = () => performance.now()) {
  let lastEscapeAtMs = Number.NEGATIVE_INFINITY;
  return (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    const nowMs = now();
    if (nowMs - lastEscapeAtMs < ESCAPE_DEBOUNCE_MS) {
      event.preventDefault();
      event.stopImmediatePropagation();
      return;
    }
    lastEscapeAtMs = nowMs;
    const back = currentEscapeHandler();
    if (!back) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    setTimeout(back, 0);
  };
}
