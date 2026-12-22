/** The fields where the system menu stays (cut, copy, paste), as in a Compose text field. */
const TEXT_FIELDS = "input, textarea, [contenteditable]:not([contenteditable='false'])";

/**
 * Compose shows no menu for a secondary click, the Menu key or a held touch outside its text
 * fields. A WebView opens the browser's own one there, whose "Refresh" and "Back" reload the app
 * (TCH-04): on Windows also when a finger that rested on the screen lifts. The app's own menus
 * listen on their elements and are not affected.
 *
 * Only real input: a controller's X sends a `contextmenu` event and reads `defaultPrevented` to know
 * whether the focused item has a menu (`controller.svelte.ts`).
 */
export function blockBrowserContextMenu(target: Pick<Window, "addEventListener">) {
  target.addEventListener("contextmenu", (event) => {
    if (!event.isTrusted || event.defaultPrevented) return;
    const element = event.target instanceof Element ? event.target : null;
    if (!element?.closest(TEXT_FIELDS)) event.preventDefault();
  });
}
