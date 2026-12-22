import { popEscapeHandler, pushEscapeHandler } from "./escapeShortcut";

/**
 * `PlatformBackHandler` (`PlatformBackHandler.desktop.kt:16-44`): while `enabled()` is true, the
 * component's back action sits on top of the Escape / controller B stack. A stable handler is
 * pushed so re-runs do not leave stale entries, and it is popped when disabled or destroyed.
 * Call it during component initialisation.
 */
export function useBackHandler(enabled: () => boolean, onBack: () => void): void {
  const handler = () => onBack();
  $effect(() => {
    if (!enabled()) return;
    pushEscapeHandler(handler);
    return () => popEscapeHandler(handler);
  });
}
