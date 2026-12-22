/**
 * Global 2D spatial navigation for the desktop shell, matching
 * Compose Desktop's directional focus traversal (`twoDimensionalFocusSearch`)
 * with clean Sidebar <-> Main transitions and column-preserving vertical moves.
 *
 * The controller manager and the keyboard dispatcher both call into this engine.
 */

import { fastOutSlowIn, HOME_ROW_REVEAL_DURATION_MS, enteringNavigationFrameDelay } from "./home/homeKeyboardAnimation";
import { cubicBezier, fastOutSlowInEasing } from "./easing";
import { topModalScope } from "./modalFocus";

export type SpatialDirection = "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight";

/**
 * Focus targets, text fields included: upstream the search field is a controller node
 * (`SearchScreen.kt:303-316`) and settings fields are Compose focus targets.
 */
const FOCUSABLE_SELECTOR =
  'button:not(:disabled), a[href], input:not([type="hidden"]):not(:disabled), textarea:not(:disabled), ' +
  'select:not(:disabled), [contenteditable="true"], [tabindex]:not([tabindex="-1"])';

/** Horizontal rows (`LazyRow` shelves upstream); `[data-focus-row]` marks every scrollable shelf row. */
const ROW_CONTAINER_SELECTOR =
  "[data-focus-row], .poster-row, .scroll-row, .comments-rail, .cast-row, .provider-row, .chip-row, .filter-row, .filters, section.shelf > .row, .rail > .row";

/**
 * The navigation rail: the sidebar or the floating top bar (`data-nav-zone="sidebar" | "topbar"`),
 * the `Navigation` focus zone upstream (`AppShellComponents.kt:664-671,786-790,965-969`).
 */
const NAV_ZONE_SELECTOR = "[data-nav-zone]";

/** `EdgeMarginBringIntoViewSpec`: keep 48 px from the viewport edges. */
const EDGE_MARGIN_PX = 48;

const TEXT_ENTRY_TYPES = new Set(["", "text", "search", "email", "url", "password", "number", "tel"]);

/**
 * A text field (Compose `inputMethodRequests != null`): it keeps Enter and the horizontal or
 * modified arrows (`PlatformKeyboardNavigation.desktop.kt:308,326-329`). Sliders, checkboxes and
 * other controls are not: the arrows move focus away from them, as upstream.
 */
export function isTextInput(el: Element | null): boolean {
  if (!el) return false;
  if (el.tagName === "TEXTAREA") return true;
  if (el.tagName === "INPUT") {
    return TEXT_ENTRY_TYPES.has((el.getAttribute("type") ?? "").toLowerCase());
  }
  return el instanceof HTMLElement && el.isContentEditable;
}

function isVisibleFocusable(el: HTMLElement): boolean {
  if (el.getAttribute("aria-hidden") === "true") return false;
  if (el.closest('[aria-hidden="true"]')) return false;
  const rect = el.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) return false;
  const style = window.getComputedStyle(el);
  if (style.visibility === "hidden" || style.display === "none" || style.pointerEvents === "none") {
    return false;
  }
  return true;
}

/**
 * The scope arrows move in: the top modal opened with `use:modalFocus`
 * (`ComposePopupFocus.active`, `PlatformKeyboardNavigation.desktop.kt:196-197`), else the last
 * `[role="dialog"][aria-modal="true"]`, else the whole document. Non-modal dialogs such as the
 * resume prompt (`NuvioFloatingPrompt`) are ordinary content like upstream `FloatingPrompt`.
 */
function activeScope(): ParentNode {
  const modal = topModalScope();
  if (modal) return modal;
  const dialogs = document.querySelectorAll<HTMLElement>('[role="dialog"][aria-modal="true"]');
  if (dialogs.length > 0) {
    return dialogs[dialogs.length - 1];
  }
  return document;
}

/**
 * Arrow-key targets. Elements under `[data-nav-skip]` stay reachable with Tab and the pointer but
 * are not spatial targets: on engine-driven screens upstream only `controllerFocusable` nodes are
 * (`ControllerFocusEngine.kt:2240-2364`), e.g. not the Home hero dots, mute or fullscreen buttons
 * (`HomeHeroSection.kt:707-717` is the only hero node).
 */
function collectFocusables(scope: ParentNode): HTMLElement[] {
  return Array.from(scope.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (el) => isVisibleFocusable(el) && !el.closest("[data-nav-skip]"),
  );
}

function rowOf(el: Element): HTMLElement | null {
  return el.closest<HTMLElement>(ROW_CONTAINER_SELECTOR);
}

/** The rendered items of a row. */
function rowItemsOf(row: HTMLElement): HTMLElement[] {
  return collectFocusables(row);
}

/** `rowItemIndex`: the item's index in its row (`data-row-index` on virtualised shelves). */
function rowIndexOf(el: HTMLElement, row: HTMLElement): number {
  const declared = el.getAttribute("data-row-index");
  if (declared !== null && declared !== "") return Number(declared);
  return rowItemsOf(row).indexOf(el);
}

function centerX(el: Element): number {
  const rect = el.getBoundingClientRect();
  return rect.left + rect.width / 2;
}

/** `lastFocusedByGroup` (`ControllerFocusEngine.kt:248,810-815`): the last focused item of each row. */
const lastFocusedByRow = new WeakMap<Element, { element: HTMLElement; key: string | null }>();

function rememberRowFocus(el: HTMLElement): void {
  const row = rowOf(el);
  if (row) lastFocusedByRow.set(row, { element: el, key: el.getAttribute("data-focus-key") });
}

/**
 * `selectBestTargetNodeInRow` (`ControllerFocusEngine.kt:1174-1196`): the row's remembered item,
 * else the item at the current item's row index, else the item nearest the current centre X.
 */
function selectBestTargetInRow(current: HTMLElement, row: HTMLElement): HTMLElement | null {
  const items = rowItemsOf(row);
  if (items.length === 0) return null;
  const remembered = lastFocusedByRow.get(row);
  if (remembered) {
    const hit =
      items.find((el) => el === remembered.element) ??
      (remembered.key !== null ? items.find((el) => el.getAttribute("data-focus-key") === remembered.key) : undefined);
    if (hit) return hit;
  }
  const currentRow = rowOf(current);
  if (currentRow) {
    const index = rowIndexOf(current, currentRow);
    if (index >= 0) {
      const match = items.find((el) => rowIndexOf(el, row) === index);
      if (match) return match;
    }
  }
  const x = centerX(current);
  return items.reduce((best, el) => (Math.abs(centerX(el) - x) < Math.abs(centerX(best) - x) ? el : best));
}

function findHorizontalTarget(
  current: HTMLElement,
  candidates: HTMLElement[],
  dir: "ArrowLeft" | "ArrowRight",
): HTMLElement | null {
  const curRect = current.getBoundingClientRect();
  const curCx = curRect.left + curRect.width / 2;
  const curCy = curRect.top + curRect.height / 2;
  const curRow = current.closest(ROW_CONTAINER_SELECTOR);

  let best: HTMLElement | null = null;
  let bestScore = Number.POSITIVE_INFINITY;

  for (const el of candidates) {
    if (el === current) continue;
    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;

    if (dir === "ArrowRight" && cx <= curCx + 4) continue;
    if (dir === "ArrowLeft" && cx >= curCx - 4) continue;

    const sameRow = curRow !== null && el.closest(ROW_CONTAINER_SELECTOR) === curRow;
    if (curRow && !sameRow) continue;

    const cross = Math.abs(cy - curCy);
    if (cross > Math.max(curRect.height, rect.height) * 0.9) continue;

    const primary =
      dir === "ArrowRight"
        ? Math.max(0, rect.left - curRect.right) + (cx - curCx) * 0.25
        : Math.max(0, curRect.left - rect.right) + (curCx - cx) * 0.25;

    const score = primary + cross * 1.5;
    if (score < bestScore) {
      bestScore = score;
      best = el;
    }
  }

  return best;
}

function findVerticalTarget(
  current: HTMLElement,
  candidates: HTMLElement[],
  dir: "ArrowUp" | "ArrowDown",
): HTMLElement | null {
  const curRect = current.getBoundingClientRect();
  const curCx = curRect.left + curRect.width / 2;
  const curCy = curRect.top + curRect.height / 2;
  const curRow = current.closest(ROW_CONTAINER_SELECTOR);

  // Gather candidates strictly in the requested vertical direction (outside the same horizontal row).
  const directional: Array<{ el: HTMLElement; rect: DOMRect; gap: number; cx: number }> = [];
  for (const el of candidates) {
    if (el === current) continue;
    if (curRow && el.closest(ROW_CONTAINER_SELECTOR) === curRow) continue;
    // Skip tiny indicator dots when moving vertically across main shelves
    if (el.classList.contains("hero-dot")) continue;
    const rect = el.getBoundingClientRect();
    const cy = rect.top + rect.height / 2;
    if (dir === "ArrowDown") {
      if (rect.top < curRect.bottom - 12 && cy <= curCy + 12) continue;
      const gap = Math.max(0, rect.top - curRect.bottom);
      directional.push({ el, rect, gap, cx: rect.left + rect.width / 2 });
    } else {
      if (rect.bottom > curRect.top + 12 && cy >= curCy - 12) continue;
      const gap = Math.max(0, curRect.top - rect.bottom);
      directional.push({ el, rect, gap, cx: rect.left + rect.width / 2 });
    }
  }

  if (directional.length === 0) return null;

  // Step 1: find the nearest vertical band (within 48 px of the closest edge gap).
  let minGap = Number.POSITIVE_INFINITY;
  for (const item of directional) {
    if (item.gap < minGap) minGap = item.gap;
  }

  // Step 2: within that nearest band, pick the element horizontally closest to `curCx`.
  let best: HTMLElement | null = null;
  let bestScore = Number.POSITIVE_INFINITY;
  for (const item of directional) {
    if (item.gap > minGap + 48) continue;
    const dx = Math.abs(item.cx - curCx);
    const score = dx + (item.gap - minGap) * 0.5;
    if (score < bestScore) {
      bestScore = score;
      best = item.el;
    }
  }

  // Entering another row picks its remembered / same-index / nearest item.
  const targetRow = best ? rowOf(best) : null;
  if (best && targetRow && targetRow !== curRow) return selectBestTargetInRow(current, targetRow) ?? best;
  return best;
}

let lastMainFocused: HTMLElement | null = null;
let activeVerticalReveal: { from: number; to: number; start: number; frame: number } | null = null;

function animateWindowScrollTo(targetY: number, enteringNavigation = false): void {
  if (activeVerticalReveal) cancelAnimationFrame(activeVerticalReveal.frame);
  const from = window.scrollY;
  const target = Math.max(0, targetY);
  if (Math.abs(target - from) < 1) { window.scrollTo(0, target); activeVerticalReveal = null; return; }
  const startFrame = () => {
  const start = performance.now();
  const state = { from, to: target, start, frame: 0 };
  const step = (now: number) => {
    const elapsed = now - state.start;
    const y = state.from + (state.to - state.from) * fastOutSlowIn(elapsed / HOME_ROW_REVEAL_DURATION_MS);
    window.scrollTo(0, y);
    if (elapsed < HOME_ROW_REVEAL_DURATION_MS) { state.frame = requestAnimationFrame(step); }
    else { window.scrollTo(0, state.to); if (activeVerticalReveal === state) activeVerticalReveal = null; }
  };
  activeVerticalReveal = state;
  state.frame = requestAnimationFrame(step);
  };
  if (enteringNavigationFrameDelay(enteringNavigation) > 0) requestAnimationFrame(() => requestAnimationFrame(startFrame)); else startFrame();
}

/** `SnappyEaseOut` (`ControllerFocusEngine.kt:266`). */
const SNAPPY_EASE_OUT = cubicBezier(0.16, 1, 0.3, 1);
let activeRowScroll: { row: HTMLElement; frame: number } | null = null;

function rowCanScroll(row: HTMLElement, direction: "ArrowLeft" | "ArrowRight"): boolean {
  return direction === "ArrowRight"
    ? row.scrollLeft + row.clientWidth < row.scrollWidth - 1
    : row.scrollLeft > 0;
}

/** `rowState.animateScrollBy(delta, tween(170, easing = SnappyEaseOut))`. */
function animateRowScrollTo(row: HTMLElement, target: number): void {
  if (activeRowScroll) cancelAnimationFrame(activeRowScroll.frame);
  const from = row.scrollLeft;
  const to = Math.max(0, Math.min(row.scrollWidth - row.clientWidth, target));
  const start = performance.now();
  const state = { row, frame: 0 };
  activeRowScroll = state;
  const step = (now: number) => {
    const fraction = Math.min(1, (now - start) / 170);
    row.scrollLeft = from + (to - from) * SNAPPY_EASE_OUT(fraction);
    if (fraction < 1) state.frame = requestAnimationFrame(step);
    else if (activeRowScroll === state) activeRowScroll = null;
  };
  state.frame = requestAnimationFrame(step);
}

/** The row's safe zone (`ControllerFocusEngine.kt:1023-1024`): 64 px or the content padding. */
function rowSafeZone(row: HTMLElement): { safeLeft: number; safeRight: number } {
  const style = window.getComputedStyle(row);
  const padStart = Number.parseFloat(style.paddingLeft) || 0;
  const padEnd = Number.parseFloat(style.paddingRight) || 0;
  const viewportWidth = row.clientWidth > 100 ? row.clientWidth : 1920;
  const safeLeft = Math.max(padStart, 64);
  return { safeLeft, safeRight: Math.max(viewportWidth - Math.max(padEnd, 64), safeLeft + 120) };
}

/**
 * `scrollHorizontalContainerToNode` (`ControllerFocusEngine.kt:1005-1105`): keeps the focused row
 * item inside the row's safe zone (card edges in window coordinates, like `unclippedBoundsInRoot`).
 */
function revealInRow(el: HTMLElement, direction: SpatialDirection | null): void {
  const row = rowOf(el);
  if (!row) return;
  const rect = el.getBoundingClientRect();
  if (rect.right <= 0 && rect.left <= 0) return;
  const { safeLeft, safeRight } = rowSafeZone(row);
  const canForward = rowCanScroll(row, "ArrowRight");
  const canBackward = rowCanScroll(row, "ArrowLeft");
  const isFirstItem = rowIndexOf(el, row) === 0;
  const scrollBy = (delta: number) => animateRowScrollTo(row, row.scrollLeft + delta);
  if (direction !== "ArrowLeft" && direction !== "ArrowRight") {
    if (rect.left >= safeLeft && rect.right <= safeRight) return;
    if (rect.right > safeRight && canForward) {
      const delta = Math.max(0, rect.right - safeRight + 24);
      if (delta > 2) scrollBy(delta);
    } else if (rect.left < safeLeft && canBackward) {
      if (isFirstItem) animateRowScrollTo(row, 0);
      else {
        const delta = Math.min(0, rect.left - safeLeft - 24);
        if (delta < -2) scrollBy(delta);
      }
    }
    return;
  }
  if (direction === "ArrowLeft") {
    if (isFirstItem) {
      if (canBackward) animateRowScrollTo(row, 0);
      return;
    }
    if (rect.left < safeLeft && canBackward) {
      const delta = Math.min(0, rect.left - safeLeft - 24);
      if (delta < -2) scrollBy(delta);
    }
    return;
  }
  if (rect.right > safeRight && canForward) {
    const delta = Math.max(0, rect.right - safeRight + 24);
    if (delta > 2) scrollBy(delta);
  }
}

/** The nearest vertically scrolling ancestor (the screen's scroll container), else null (window). */
function scrollContainerOf(el: Element): HTMLElement | null {
  for (let node = el.parentElement; node && node !== document.body; node = node.parentElement) {
    const overflowY = window.getComputedStyle(node).overflowY ?? "";
    if (/(auto|scroll|overlay)/.test(overflowY) && node.scrollHeight > node.clientHeight + 1) return node;
  }
  return null;
}

/**
 * `EdgeMarginBringIntoViewSpec.calculateScrollDistance` (`NuvioFocusable.kt:75-81`) over Compose's
 * `defaultCalculateScrollDistance`: keep 48 px from the edges when the item fits with them.
 */
function edgeMarginScrollDistance(offset: number, size: number, containerSize: number): number {
  const edge = size + EDGE_MARGIN_PX * 2 <= containerSize ? EDGE_MARGIN_PX : 0;
  const leading = offset - edge;
  const trailing = leading + size + edge * 2;
  if (leading >= 0 && trailing <= containerSize) return 0;
  if (leading < 0 && trailing > containerSize) return 0;
  return Math.abs(leading) < Math.abs(trailing - containerSize) ? leading : trailing - containerSize;
}

/**
 * Compose-driven screens (details, streams, settings, ...) reveal focus with `BringIntoView` and the
 * 48 dp edge margin (`App.kt:146`), the smallest scroll that shows the item, in its row and page.
 */
function bringIntoViewWithEdgeMargin(el: HTMLElement): void {
  const rect = el.getBoundingClientRect();
  const row = rowOf(el);
  if (row) {
    const rowRect = row.getBoundingClientRect();
    const dx = edgeMarginScrollDistance(rect.left - rowRect.left, rect.width, row.clientWidth || rowRect.width);
    if (Math.abs(dx) > 0.5) animateRowScrollTo(row, row.scrollLeft + dx);
  }
  const container = scrollContainerOf(el);
  if (container) {
    const containerRect = container.getBoundingClientRect();
    const dy = edgeMarginScrollDistance(rect.top - containerRect.top, rect.height, container.clientHeight);
    if (Math.abs(dy) > 0.5) container.scrollBy({ top: dy, behavior: "smooth" });
  } else {
    const dy = edgeMarginScrollDistance(rect.top, rect.height, window.innerHeight);
    if (Math.abs(dy) > 0.5) animateWindowScrollTo(window.scrollY + dy);
  }
}

function focusAndReveal(
  el: HTMLElement,
  vertical: boolean,
  enteringNavigation = false,
  direction: SpatialDirection | null = null,
) {
  el.focus({ preventScroll: true });
  if (el.closest("main")) {
    lastMainFocused = el;
  }
  if (el.closest(NAV_ZONE_SELECTOR)) lastNavigationFocused = el;
  rememberRowFocus(el);
  if (el.closest("[data-compose-route]")) {
    bringIntoViewWithEdgeMargin(el);
    return;
  }
  revealInRow(el, direction);

  // Vertical reveal: center the whole shelf/section (including its title header)
  // in the viewport so the shelf title and top focus ring are never clipped.
  if (vertical) {
    const section = el.closest<HTMLElement>("section.shelf, .shelf-gap, .detail-section, header.hero") ?? el;
    const rect = section.getBoundingClientRect();
    const vh = window.innerHeight;
    if (section.matches("header.hero")) {
      animateWindowScrollTo(0, enteringNavigation);
    } else {
      const desiredTop = Math.max(EDGE_MARGIN_PX, (vh - rect.height) / 2);
      const targetScrollY = Math.max(0, window.scrollY + rect.top - desiredTop);
      animateWindowScrollTo(targetScrollY, enteringNavigation);
    }
  }
}

function currentFocusable(scope: ParentNode): HTMLElement | null {
  const active = document.activeElement;
  // A modal container holding focus (`use:modalFocus`) is not an item: the next arrow seeds one.
  return active instanceof HTMLElement &&
    active !== document.body &&
    active !== scope &&
    (scope === document || scope.contains(active)) &&
    isVisibleFocusable(active)
    ? active
    : null;
}

/** `minWithOrNull(compareBy({ (top / 32).toInt() }, { left }))` (`ControllerFocusEngine.kt:756-759`). */
function topLeftOf(candidates: HTMLElement[]): HTMLElement | null {
  let best: HTMLElement | null = null;
  let bestBand = Number.POSITIVE_INFINITY;
  let bestLeft = Number.POSITIVE_INFINITY;
  for (const el of candidates) {
    const rect = el.getBoundingClientRect();
    const band = Math.trunc(rect.top / 32);
    if (band < bestBand || (band === bestBand && rect.left < bestLeft)) {
      best = el;
      bestBand = band;
      bestLeft = rect.left;
    }
  }
  return best;
}

function isOnScreen(el: HTMLElement): boolean {
  const rect = el.getBoundingClientRect();
  return rect.bottom > 0 && rect.top < window.innerHeight;
}

/**
 * Entry focus of the active screen (`ControllerFocusEngine.ensureValidFocus`,
 * `ControllerFocusEngine.kt:685-779`): the visible top-left item, and on Home a shelf item rather
 * than the hero (`:726-731`, `FirstPosterEntry` in `NuvioFocusable.kt`). Only visible elements
 * count: Home stays mounted but hidden under the other tabs (`.home-persist.hidden`).
 */
function firstFocusable(scope: ParentNode): HTMLElement | null {
  const isDialog = scope !== document;
  const root = isDialog ? scope : (document.querySelector<HTMLElement>("main") ?? document);
  const candidates = collectFocusables(root);
  if (candidates.length === 0) return isDialog ? null : (collectFocusables(document)[0] ?? null);
  const onScreen = candidates.filter(isOnScreen);
  let pool = onScreen.length > 0 ? onScreen : candidates;
  if (!isDialog) {
    const shelfItems = pool.filter(
      (el) => el.closest("[data-home-screen]") !== null && el.closest(ROW_CONTAINER_SELECTOR) !== null,
    );
    if (shelfItems.length > 0) pool = shelfItems;
  }
  return topLeftOf(pool);
}

/** Seeds a valid focus target when nothing is focused (`ensureValidFocus`). */
export function ensureValidFocus(): boolean {
  const scope = activeScope();
  if (currentFocusable(scope)) return true;
  const target = firstFocusable(scope);
  if (!target || !isVisibleFocusable(target)) return false;
  focusAndReveal(target, false);
  return true;
}

/**
 * Right/Left at the edge of a horizontally scrollable row: scroll the row by one card and focus
 * the item that becomes visible (`ControllerFocusEngine.kt:2051-2120`): the delta is the
 * current card's overflow past the 64 px safe edge plus one card, a 16 px gap and 24 px; the row
 * animates for 170 ms with `SnappyEaseOut`, then up to 7 tries 30 ms apart pick the new target.
 */
function scrollRowAtEdge(
  row: HTMLElement,
  current: HTMLElement,
  direction: "ArrowLeft" | "ArrowRight",
  candidatesOf: () => HTMLElement[],
): void {
  const cardRect = current.getBoundingClientRect();
  const { safeLeft, safeRight } = rowSafeZone(row);
  const cardWidth = cardRect.width > 50 ? cardRect.width : 240;
  const gap = 16;
  if (direction === "ArrowLeft" && rowIndexOf(current, row) === 0) {
    animateRowScrollTo(row, 0);
    return;
  }
  let delta: number;
  if (direction === "ArrowRight") {
    const lastEnd = Math.max(cardRect.right, safeRight);
    delta = Math.max(0, lastEnd - safeRight) + cardWidth + gap + 24;
  } else {
    const firstStart = Math.min(cardRect.left, safeLeft);
    delta = -(Math.max(0, safeLeft - firstStart) + cardWidth + gap + 24);
  }
  animateRowScrollTo(row, row.scrollLeft + delta);
  void (async () => {
    await new Promise((resolve) => setTimeout(resolve, 170));
    for (let attempt = 0; attempt <= 6; attempt += 1) {
      await new Promise((resolve) => setTimeout(resolve, 30));
      if (document.activeElement !== current) return;
      const next = findHorizontalTarget(current, candidatesOf(), direction);
      if (next) {
        focusAndReveal(next, false, false, direction);
        return;
      }
    }
  })();
}

/**
 * Seeds focus on the incoming screen after a route or tab change
 * (`PlatformKeyboardNavigation.desktop.kt:235-245`, `ControllerFocusEngine.onRouteOrTabChanged`
 * `:428-512`): when focus is not already inside the active screen, the screen's entry item gets it
 * (without scrolling). Returns true when focus was moved.
 */
export function seedRouteFocus(): boolean {
  const scope = activeScope();
  const root = scope !== document ? scope : document.querySelector<HTMLElement>("main");
  const active = document.activeElement;
  if (
    root &&
    active instanceof HTMLElement &&
    active !== document.body &&
    active !== root &&
    (root as Node).contains(active) &&
    isVisibleFocusable(active)
  ) {
    return false;
  }
  const target = firstFocusable(scope);
  if (!target) return false;
  target.focus({ preventScroll: true });
  if (target.closest("main")) lastMainFocused = target;
  rememberRowFocus(target);
  return true;
}

/** `lastFocusedByZone[Content]`: the last focused element of the screen content. */
let lastContentFocus: HTMLElement | null = null;

/** Records content focus (keyboard or pointer) for the route memory. */
export function noteFocusIn(target: EventTarget | null): void {
  if (!(target instanceof HTMLElement)) return;
  if (topModalScope()?.contains(target)) return;
  if (target.closest("main")) lastContentFocus = target;
}

const PENDING_RESTORE_POLL_MS = 40;
const PENDING_RESTORE_TIMEOUT_MS = 1500;
// `ControllerFocusEngine.kt:416-426` (`RouteFocusMemory`) remembers node ids, not DOM nodes:
// a strong element keeps every unmounted Details/Catalog screen alive. `WeakRef` is only the
// fallback for elements without a `data-focus-key`.
const routeFocusHistory = new Map<string, { ref: WeakRef<HTMLElement>; key: string | null }>();
let activeRouteKey: string | null = null;
let routeFocusTimer: ReturnType<typeof setTimeout> | null = null;

function savedRouteTarget(saved: { ref: WeakRef<HTMLElement>; key: string | null }): HTMLElement | null {
  const element = saved.ref.deref();
  if (element && element.isConnected && isVisibleFocusable(element)) return element;
  if (saved.key === null) return null;
  const main = document.querySelector<HTMLElement>("main");
  return main ? (collectFocusables(main).find((el) => el.getAttribute("data-focus-key") === saved.key) ?? null) : null;
}

function focusIsInsideActiveScreen(): boolean {
  const scope = activeScope();
  const root = scope !== document ? scope : document.querySelector<HTMLElement>("main");
  const active = document.activeElement;
  return (
    root !== null &&
    active instanceof HTMLElement &&
    active !== document.body &&
    active !== root &&
    (root as Node).contains(active) &&
    isVisibleFocusable(active)
  );
}

/**
 * `ControllerFocusEngine.onRouteOrTabChanged` (`:416-512`): the route being left keeps its focused
 * item, and the incoming route restores its saved item (polling every 40 ms for up to 1.5 s while
 * it renders, then `ensureValidFocus`), or seeds its entry item once it settles (180 ms,
 * `PlatformKeyboardNavigation.desktop.kt:235-245`). Focus the incoming screen already took itself
 * (the search field) is kept.
 */
export function onRouteChanged(routeKey: string): void {
  if (activeRouteKey === routeKey) return;
  if (activeRouteKey !== null && lastContentFocus) {
    routeFocusHistory.set(activeRouteKey, {
      ref: new WeakRef(lastContentFocus),
      key: lastContentFocus.getAttribute("data-focus-key"),
    });
  }
  activeRouteKey = routeKey;
  if (routeFocusTimer !== null) clearTimeout(routeFocusTimer);
  const saved = routeFocusHistory.get(routeKey) ?? null;
  const startedAt = performance.now();
  const attempt = () => {
    routeFocusTimer = null;
    if (activeRouteKey !== routeKey) return;
    if (saved) {
      if (focusIsInsideActiveScreen()) return;
      const target = savedRouteTarget(saved);
      if (target) {
        target.focus({ preventScroll: true });
        if (target.closest("main")) lastMainFocused = target;
        rememberRowFocus(target);
        revealInRow(target, null);
        return;
      }
      if (performance.now() - startedAt < PENDING_RESTORE_TIMEOUT_MS) {
        routeFocusTimer = setTimeout(attempt, PENDING_RESTORE_POLL_MS);
        return;
      }
    }
    seedRouteFocus();
  };
  routeFocusTimer = setTimeout(attempt, saved ? 0 : 180);
}

function navigationZone(): HTMLElement | null {
  return document.querySelector<HTMLElement>(NAV_ZONE_SELECTOR);
}

/** The selected rail item (`isDefaultFocus = selected`), else the item nearest `near`. */
function navigationEntry(zone: HTMLElement, near: HTMLElement | null, axis: "x" | "y"): HTMLElement | null {
  const selected = zone.querySelector<HTMLElement>('[aria-current="page"]');
  if (selected && isVisibleFocusable(selected)) return selected;
  const items = collectFocusables(zone);
  if (items.length === 0) return null;
  if (!near) return items[0];
  const nearRect = near.getBoundingClientRect();
  const centre = (rect: DOMRect) =>
    axis === "x" ? rect.left + rect.width / 2 : rect.top + rect.height / 2;
  const target = centre(nearRect);
  return items.reduce((best, el) =>
    Math.abs(centre(el.getBoundingClientRect()) - target) < Math.abs(centre(best.getBoundingClientRect()) - target)
      ? el
      : best,
  );
}

/**
 * Content entry from the rail (`ControllerFocusEngine.kt:2203-2219`): the remembered content item,
 * else the top-most then left-most one.
 */
function contentEntryFromNavigation(main: HTMLElement): HTMLElement | null {
  if (lastMainFocused && main.contains(lastMainFocused) && isVisibleFocusable(lastMainFocused)) {
    return lastMainFocused;
  }
  const items = collectFocusables(main);
  let best: HTMLElement | null = null;
  for (const el of items) {
    if (!best) {
      best = el;
      continue;
    }
    const a = el.getBoundingClientRect();
    const b = best.getBoundingClientRect();
    if (a.top < b.top || (a.top === b.top && a.left < b.left)) best = el;
  }
  return best;
}

/** Moves focus in a direction; returns true when the engine consumed the move. */
export function spatialNavigate(direction: SpatialDirection, enteringNavigation = false): boolean {
  const scope = activeScope();
  const isDialog = scope !== document;
  const current = currentFocusable(scope);

  if (!current) {
    const target = firstFocusable(scope);
    if (target && isVisibleFocusable(target)) {
      focusAndReveal(target, false);
      return true;
    }
    return false;
  }

  const navZone = !isDialog ? navigationZone() : null;
  const main = !isDialog ? document.querySelector<HTMLElement>("main") : null;
  const inNavigation = navZone !== null && navZone.contains(current);
  const inMain = main !== null && main.contains(current);

  if (inNavigation) {
    // `ControllerFocusEngine.kt:2001-2026,2202-2226`: move inside the rail first; Down (and Right
    // from the sidebar) enters the content; Left/Up at the rail edge stay in the rail.
    const items = collectFocusables(navZone);
    const next =
      direction === "ArrowLeft" || direction === "ArrowRight"
        ? findHorizontalTarget(current, items, direction)
        : findVerticalTarget(current, items, direction);
    if (next) {
      focusAndReveal(next, false);
      return true;
    }
    const topBar = navZone.getAttribute("data-nav-zone") === "topbar";
    if (main && (direction === "ArrowDown" || (!topBar && direction === "ArrowRight"))) {
      const target = contentEntryFromNavigation(main);
      if (target) {
        focusAndReveal(target, false);
        return true;
      }
    }
    return true;
  }

  // `SettingsScreen.kt:1043-1060`: the settings categories are one column; Up on the first and
  // Down on the last are cancelled, and Right goes to the content entry (`ContentEntry`, the
  // first focusable of the page).
  const column = current.closest<HTMLElement>("[data-focus-column]");
  if (column) {
    if (direction === "ArrowUp" || direction === "ArrowDown") {
      const next = findVerticalTarget(current, collectFocusables(column), direction);
      if (next) focusAndReveal(next, true, enteringNavigation, direction);
      return true;
    }
    if (direction === "ArrowRight") {
      const entry = column.parentElement?.querySelector<HTMLElement>("[data-focus-entry]") ?? null;
      const target = entry ? (collectFocusables(entry)[0] ?? null) : null;
      if (target) {
        focusAndReveal(target, true, enteringNavigation, direction);
        return true;
      }
    }
  }

  const searchScope = inMain && main ? main : scope;
  const candidates = collectFocusables(searchScope);

  if (direction === "ArrowLeft" || direction === "ArrowRight") {
    const next = findHorizontalTarget(current, candidates, direction);
    if (next) {
      focusAndReveal(next, false, false, direction);
      return true;
    }
    const row = current.closest<HTMLElement>(ROW_CONTAINER_SELECTOR);
    if (row && rowCanScroll(row, direction)) {
      scrollRowAtEdge(row, current, direction, () => collectFocusables(searchScope));
      return true;
    }
    // `ControllerFocusEngine.kt:2125-2143`: at the left edge of the content, the rail's selected
    // item (else the one nearest in Y) takes focus, in the sidebar and the top bar alike.
    if (direction === "ArrowLeft" && inMain && navZone) {
      const target = navigationEntry(navZone, current, "y");
      if (target) {
        focusAndReveal(target, false);
        return true;
      }
    }
    return false;
  }

  const next = findVerticalTarget(current, candidates, direction);
  if (next) {
    focusAndReveal(next, true, enteringNavigation, direction);
    return true;
  }
  // `ControllerFocusEngine.kt:1898-1907`: Up at the top of a content page that cannot scroll up
  // goes to the rail's selected item.
  if (direction === "ArrowUp" && inMain && navZone && window.scrollY <= 0) {
    const target = navigationEntry(navZone, current, "x");
    if (target) {
      focusAndReveal(target, false);
      return true;
    }
  }
  return false;
}

/** `onSelect`: activates the focused control (native button/link click). */
export function activateSpatialFocus(): boolean {
  const scope = activeScope();
  const current = currentFocusable(scope);
  if (!current) return false;
  if (isTextInput(current)) {
    current.focus();
    return true;
  }
  current.click();
  return true;
}

/**
 * `scrollActivePage` (`ControllerFocusEngine.kt:635-652`): when focus cannot move further, scroll the
 * active page by 70 % of its viewport, without animation.
 */
export function spatialScrollPage(down: boolean): boolean {
  const active = document.activeElement;
  const container = active instanceof HTMLElement && active !== document.body ? scrollContainerOf(active) : null;
  const viewport = container ? container.clientHeight : window.innerHeight;
  const delta = (down ? 1 : -1) * viewport * 0.7;
  if (container) container.scrollBy({ top: delta, behavior: "instant" });
  else window.scrollBy({ top: delta, behavior: "instant" });
  return true;
}

/**
 * Controller LT / RT (`ControllerFocusEngine.kt:1508-1521`, `scrollPage` `:1566-1610`): scroll the
 * active page 520 px up / down over 220 ms, then focus the top-most / bottom-most visible item.
 */
export function spatialTriggerPage(up: boolean): boolean {
  const scope = activeScope();
  const current = currentFocusable(scope);
  const container = current ? scrollContainerOf(current) : null;
  const delta = up ? -520 : 520;
  if (container) {
    const from = container.scrollTop;
    const start = performance.now();
    const step = (now: number) => {
      const fraction = Math.min(1, (now - start) / 220);
      container.scrollTop = from + delta * fastOutSlowInEasing(fraction);
      if (fraction < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  } else {
    const from = window.scrollY;
    const start = performance.now();
    const step = (now: number) => {
      const fraction = Math.min(1, (now - start) / 220);
      window.scrollTo(0, from + delta * fastOutSlowInEasing(fraction));
      if (fraction < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }
  setTimeout(() => {
    const root = scope !== document ? scope : document.querySelector<HTMLElement>("main");
    if (!root) return;
    const visible = collectFocusables(root).filter(isOnScreen);
    if (visible.length === 0) return;
    const target = visible.reduce((best, el) => {
      const a = el.getBoundingClientRect();
      const b = best.getBoundingClientRect();
      return up ? (a.top < b.top ? el : best) : a.bottom > b.bottom ? el : best;
    });
    target.focus({ preventScroll: true });
    if (target.closest("main")) lastMainFocused = target;
    rememberRowFocus(target);
  }, 240);
  return true;
}

export function spatialAnalogScroll(dx: number, dy: number): boolean {
  if (Math.abs(dy) > 0.05) {
    window.scrollBy({ top: dy * 32, behavior: "auto" });
    return true;
  }
  if (Math.abs(dx) > 0.1) {
    const current = currentFocusable(activeScope());
    const row = current?.closest<HTMLElement>(ROW_CONTAINER_SELECTOR);
    if (row) {
      row.scrollBy({ left: dx * 24, behavior: "auto" });
      return true;
    }
  }
  return false;
}

/** True while focus sits in the navigation rail (sidebar or top bar). */
export function isFocusInNavigationZone(): boolean {
  const zone = navigationZone();
  const active = document.activeElement;
  return zone !== null && active instanceof HTMLElement && zone.contains(active);
}

let lastNavigationFocused: HTMLElement | null = null;

/**
 * `toggleNavigationZoneFocus` (`ControllerFocusEngine.kt:1540-1564`, controller View / B in the
 * rail): from the rail back to the remembered content item, else into the rail's last focused,
 * selected or first item.
 */
export function toggleNavigationZoneFocus(): boolean {
  const zone = navigationZone();
  const main = document.querySelector<HTMLElement>("main");
  const current = currentFocusable(activeScope());
  if (!zone || !current) {
    return ensureValidFocus();
  }
  if (zone.contains(current)) {
    lastNavigationFocused = current;
    const target = main ? contentEntryFromNavigation(main) : null;
    if (target) {
      focusAndReveal(target, false);
      return true;
    }
    return false;
  }
  const target =
    lastNavigationFocused && zone.contains(lastNavigationFocused) && isVisibleFocusable(lastNavigationFocused)
      ? lastNavigationFocused
      : navigationEntry(zone, null, "y");
  if (target) {
    focusAndReveal(target, false);
    return true;
  }
  return false;
}

/**
 * `onOpenNavigation` (`MainAppContent.kt:1469-1480`, controller Menu / Ctrl+B): focuses the selected
 * tab in the top bar or the sidebar. Returns false when there is no rail on screen.
 */
export function focusNavigationZone(): boolean {
  const zone = navigationZone();
  const selected = zone?.querySelector<HTMLElement>('[aria-current="page"]') ?? null;
  if (!selected || !isVisibleFocusable(selected)) return false;
  focusAndReveal(selected, false);
  return true;
}

/**
 * Y with a visible controller text input on screen focuses it (`ControllerFocusEngine.kt:1485-1495`);
 * upstream only the search field is such a node (`isTextInput = true`, `SearchScreen.kt:303-316`),
 * marked `[data-controller-text-input]` in the port.
 */
export function focusVisibleTextInput(): boolean {
  const scope = activeScope();
  const preferred = Array.from(
    scope.querySelectorAll<HTMLElement>("[data-controller-text-input]"),
  ).find(isVisibleFocusable);
  if (!preferred) return false;
  preferred.focus();
  return true;
}

export function hasOpenDialog(): boolean {
  return (
    topModalScope() !== null ||
    document.querySelector('[role="dialog"][aria-modal="true"]') !== null
  );
}

/**
 * True while a modal owns focus but the focused element sits behind it: Enter must not activate
 * the screen under a popup (upstream the popup has its own focus owner).
 */
export function isFocusBehindActiveScope(): boolean {
  const scope = activeScope();
  if (scope === document) return false;
  const active = document.activeElement;
  return active instanceof HTMLElement && active !== document.body && !(scope as Node).contains(active);
}

/**
 * The part of `el` its clipping ancestors leave visible (scrolled rows, scroll panes), in window
 * coordinates; null when nothing is visible.
 */
export function focusRingClipRect(el: HTMLElement): { left: number; top: number; right: number; bottom: number } | null {
  const rect = el.getBoundingClientRect();
  let left = rect.left;
  let top = rect.top;
  let right = rect.right;
  let bottom = rect.bottom;
  for (let node = el.parentElement; node && node !== document.body; node = node.parentElement) {
    const style = window.getComputedStyle(node);
    const clipsX = (style.overflowX ?? "visible") !== "visible";
    const clipsY = (style.overflowY ?? "visible") !== "visible";
    if (!clipsX && !clipsY) continue;
    const box = node.getBoundingClientRect();
    if (clipsX) {
      left = Math.max(left, box.left);
      right = Math.min(right, box.right);
    }
    if (clipsY) {
      top = Math.max(top, box.top);
      bottom = Math.min(bottom, box.bottom);
    }
  }
  if (right <= left || bottom <= top) return null;
  return { left, top, right, bottom };
}
