/**
 * Keyboard focus ownership for dialogs, sheets, popups and overlays.
 *
 * Upstream, Compose dialogs and modal sheets own their own focus manager
 * (`ComposePopupFocus.kt`, pushed by `BottomSheet.kt:69-70`; the arrow bridge moves focus inside the
 * top one, `PlatformKeyboardNavigation.desktop.kt:196-197`), so Enter, Space and Tab never reach
 * the screen behind, and the main window keeps its focused element for when the popup closes.
 * Overlay-zone nodes (poster actions, dropdown items) take the spatial focus as soon as they appear
 * while navigating (`ControllerFocusEngine.kt:518-531`), and closing them restores the content
 * focus (`:596-633`).
 *
 * `use:modalFocus` gives a DOM modal the same ownership: it becomes the active navigation scope,
 * takes DOM focus when it opens (its container, or with `overlay` its top-left item while
 * navigating), keeps Tab inside (wrapping, like Compose's focus order inside one owner) and hands
 * focus back to the element that opened it.
 */

const scopes: HTMLElement[] = [];

const TABBABLE_SELECTOR =
  'button:not(:disabled), a[href], input:not(:disabled):not([type="hidden"]), select:not(:disabled), ' +
  'textarea:not(:disabled), [contenteditable="true"], [tabindex]:not([tabindex="-1"])';

/** The most recently opened modal that is still in the document. */
export function topModalScope(): HTMLElement | null {
  for (let index = scopes.length - 1; index >= 0; index -= 1) {
    if (scopes[index].isConnected) return scopes[index];
  }
  return null;
}

function isNavigating(): boolean {
  return document.documentElement.dataset.navActive === "true";
}

function isShown(el: HTMLElement): boolean {
  const rect = el.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) return false;
  const style = window.getComputedStyle(el);
  return style.visibility !== "hidden" && style.display !== "none";
}

function tabbablesOf(node: HTMLElement): HTMLElement[] {
  return Array.from(node.querySelectorAll<HTMLElement>(TABBABLE_SELECTOR)).filter(
    (el) => isShown(el) && !el.closest('[aria-hidden="true"]'),
  );
}

/**
 * Overlay entry focus (`ControllerFocusEngine.kt:518-531`): while navigating, the `[data-default-focus]`
 * item, else the top-left one. Returns true when focus moved.
 */
export function focusOverlayEntry(node: HTMLElement): boolean {
  if (!isNavigating()) return false;
  const items = tabbablesOf(node);
  const target =
    items.find((el) => el.hasAttribute("data-default-focus")) ??
    items.reduce<HTMLElement | null>((best, el) => {
      if (!best) return el;
      const a = el.getBoundingClientRect();
      const b = best.getBoundingClientRect();
      return a.top < b.top || (a.top === b.top && a.left < b.left) ? el : best;
    }, null);
  if (!target) return false;
  target.focus({ preventScroll: true });
  return true;
}

export interface ModalFocusOptions {
  /** Overlay-zone modal: take the top-left item while navigating (poster actions, dropdowns). */
  overlay?: boolean;
  /**
   * A full-screen route shown as a modal (the streams panel): its top-left item takes focus on
   * open whatever the input mode, like the route seeding of
   * `PlatformKeyboardNavigation.desktop.kt:235-245`.
   */
  entry?: boolean;
}

function focusTopLeft(node: HTMLElement): boolean {
  const items = tabbablesOf(node);
  const target = items.reduce<HTMLElement | null>((best, el) => {
    if (!best) return el;
    const a = el.getBoundingClientRect();
    const b = best.getBoundingClientRect();
    const bandA = Math.trunc(a.top / 32);
    const bandB = Math.trunc(b.top / 32);
    return bandA < bandB || (bandA === bandB && a.left < b.left) ? el : best;
  }, null);
  if (!target) return false;
  target.focus({ preventScroll: true });
  return true;
}

export function modalFocus(node: HTMLElement, options: ModalFocusOptions = {}) {
  const active = document.activeElement;
  const opener =
    active instanceof HTMLElement && active !== document.body && !node.contains(active) ? active : null;
  scopes.push(node);
  node.setAttribute("data-modal-scope", "");
  if (!node.hasAttribute("tabindex")) node.setAttribute("tabindex", "-1");
  const entered = (options.overlay && focusOverlayEntry(node)) || (options.entry && focusTopLeft(node));
  if (!entered) node.focus({ preventScroll: true });

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Tab" || event.defaultPrevented || topModalScope() !== node) return;
    const items = tabbablesOf(node);
    event.preventDefault();
    if (items.length === 0) {
      node.focus({ preventScroll: true });
      return;
    }
    const index = items.indexOf(document.activeElement as HTMLElement);
    const next = event.shiftKey
      ? items[index <= 0 ? items.length - 1 : index - 1]
      : items[index < 0 || index >= items.length - 1 ? 0 : index + 1];
    next.focus({ preventScroll: true });
  };
  node.addEventListener("keydown", onKeyDown);

  return {
    destroy() {
      node.removeEventListener("keydown", onKeyDown);
      const index = scopes.lastIndexOf(node);
      if (index >= 0) scopes.splice(index, 1);
      const current = document.activeElement;
      const focusWasInside = !current || current === document.body || current === node || node.contains(current);
      if (focusWasInside && opener && opener.isConnected && isShown(opener)) {
        opener.focus({ preventScroll: true });
      }
    },
  };
}
