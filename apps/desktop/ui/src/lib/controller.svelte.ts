import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n.svelte";
import {
  activateSpatialFocus,
  ensureValidFocus,
  focusRingClipRect,
  focusVisibleTextInput,
  hasOpenDialog,
  isFocusBehindActiveScope,
  isFocusInNavigationZone,
  isTextInput,
  noteFocusIn,
  spatialAnalogScroll,
  spatialNavigate,
  spatialScrollPage,
  spatialTriggerPage,
  toggleNavigationZoneFocus,
  type SpatialDirection,
} from "./desktopSpatialNav";
import {
  ensureControllerSoundLoaded,
  playControllerBack,
  playControllerNavigate,
  playControllerSelect,
} from "./controllerSounds.svelte";
import { createEscapeKeyListener, currentEscapeHandler } from "./escapeShortcut";

/** `ControllerModels.kt` normalized event model (matches `nuvio_platform::controller` JSON). */
export type ControllerDirection = "up" | "down" | "left" | "right";
export type XboxButton =
  | "a"
  | "b"
  | "x"
  | "y"
  | "lb"
  | "rb"
  | "lt"
  | "rt"
  | "ls"
  | "rs"
  | "dpadup"
  | "dpaddown"
  | "dpadleft"
  | "dpadright"
  | "view"
  | "menu";

export type ControllerEvent =
  | { type: "navigate"; direction: ControllerDirection; isRepeat?: boolean }
  | { type: "buttonPressed"; button: XboxButton | string }
  | { type: "buttonReleased"; button: XboxButton | string }
  | { type: "analogScroll"; dx: number; dy: number };

export type ControllerScreenType =
  | "ProfileSelection"
  | "Home"
  | "Search"
  | "Library"
  | "Settings"
  | "Catalog"
  | "Details"
  | "Streams"
  | "Player"
  | "WatchParty"
  | "Downloads"
  | "Modal"
  | "ModalOverlay";

export interface ControllerHintItem {
  glyph: ControllerGlyph;
  actionLabel: string;
}

export type ControllerGlyph =
  | "A"
  | "B"
  | "X"
  | "Y"
  | "LB"
  | "RB"
  | "LB_RB"
  | "LT"
  | "RT"
  | "LT_RT"
  | "DPad"
  | "LS"
  | "RS"
  | "View"
  | "Menu";

/** `ControllerScreenContext` (`ControllerModels.kt:95-111`). */
export interface ControllerScreenContext {
  screenType: ControllerScreenType;
  customHints?: ControllerHintItem[] | null;
  canNavigateBack?: boolean;
  hasSeasonsOrTabs?: boolean;
  seasonsOrTabsLabel?: string | null;
  selectLabel?: string | null;
  backLabel?: string | null;
  secondaryActionLabel?: string | null;
  tertiaryActionLabel?: string | null;
  lbLabel?: string | null;
  rbLabel?: string | null;
  viewLabel?: string | null;
  menuLabel?: string | null;
  dPadLabel?: string | null;
  rightStickLabel?: string | null;
}

export interface ControllerShellHandlers {
  onBumperLeft?: () => boolean;
  onBumperRight?: () => boolean;
  onActionX?: () => boolean;
  onActionY?: () => boolean;
  onMenuButton?: () => boolean;
}

/** `ControllerManager` (`ControllerModels.kt:116-260`). */
export const controllerState = $state<{
  isControllerActive: boolean;
  isNavigationActive: boolean;
  connectedControllerCount: number;
  screenContext: ControllerScreenContext;
}>({
  isControllerActive: false,
  isNavigationActive: false,
  connectedControllerCount: 0,
  screenContext: { screenType: "Home" },
});

let shellHandlers: ControllerShellHandlers = {};
let focusRingElement: HTMLDivElement | null = null;
let focusRingFrame = 0;

function ensureFocusRingElement(): HTMLDivElement {
  if (focusRingElement && focusRingElement.isConnected) return focusRingElement;
  const ring = document.createElement("div");
  ring.className = "nuvio-navigation-focus-ring";
  ring.setAttribute("aria-hidden", "true");
  ring.style.display = "none";
  document.body.appendChild(ring);
  focusRingElement = ring;
  return ring;
}

function updateFocusRing() {
  const ring = focusRingElement;
  if (!controllerState.isNavigationActive) {
    if (ring) ring.style.display = "none";
    return;
  }
  const active = document.activeElement;
  if (
    !(active instanceof HTMLElement) ||
    active === document.body ||
    active.getAttribute("aria-hidden") === "true" ||
    active.closest('[aria-hidden="true"]')
  ) {
    ensureFocusRingElement().style.display = "none";
    return;
  }
  // `NuvioPosterCard` (ShelfComponents.kt:650-671) and friends draw the ring on the artwork /
  // shape target, not the whole focusable (titles stay outside). Fall back to the focused element.
  const designated =
    active.querySelector<HTMLElement>("[data-focus-ring-target]") ??
    (active.hasAttribute("data-focus-ring-target")
      ? active
      : active.closest<HTMLElement>("[data-focus-ring-target]"));
  const target =
    designated && designated.getBoundingClientRect().width >= 2 ? designated : active;
  const rect = target.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) {
    ensureFocusRingElement().style.display = "none";
    return;
  }
  // The focused element sits behind an open modal: its ring is covered, as upstream draws it
  // under the popup.
  if (isFocusBehindActiveScope()) {
    ensureFocusRingElement().style.display = "none";
    return;
  }
  // The ring is part of the element (`Modifier.border`), so ancestors that clip the element (a
  // scrolled row, a scroll pane) clip the ring too.
  const clip = focusRingClipRect(target);
  if (!clip || clip.right - clip.left < 1 || clip.bottom - clip.top < 1) {
    ensureFocusRingElement().style.display = "none";
    return;
  }
  const element = ensureFocusRingElement();
  const radius =
    target.dataset.focusRingRadius ?? window.getComputedStyle(target).borderRadius;
  const radiusValue = /^\d+(\.\d+)?$/.test(radius) ? `${radius}px` : radius;
  const requestedWidth = Number(target.dataset.focusRingWidth ?? 3);
  const thickness =
    Number.isFinite(requestedWidth) && requestedWidth > 0
      ? Math.min(requestedWidth, 8)
      : 3;
  // `NuvioFocusable.kt:35-65`: `border(width, focusRingBrush(), shape)` draws the stroke inside the
  // element's bounds; default 3 dp, `HomeHeroSection.kt:946` uses 2 dp.
  element.style.display = "block";
  element.style.padding = `${thickness}px`;
  element.style.left = `${rect.left}px`;
  element.style.top = `${rect.top}px`;
  element.style.width = `${rect.width}px`;
  element.style.height = `${rect.height}px`;
  element.style.borderRadius = radiusValue && radiusValue !== "0px" ? radiusValue : "6px";
  element.style.clipPath = `inset(${clip.top - rect.top}px ${rect.right - clip.right}px ${rect.bottom - clip.bottom}px ${clip.left - rect.left}px)`;
  // `ThemeAccent.kt:15-17`: `Brush.linearGradient(accentGradient)` runs from the element's top-left
  // to its bottom-right corner; the CSS angle that matches it is 180deg - atan(width / height).
  const stops = focusRingGradientStops();
  element.style.backgroundImage = stops
    ? `linear-gradient(${180 - (Math.atan2(rect.width, rect.height) * 180) / Math.PI}deg, ${stops})`
    : "none";
}

let cachedGradientSource = "";
let cachedGradientStops: string | null = null;

/** The colour stops of `--nuvio-focus-ring-gradient` (`none` for a solid ring). */
function focusRingGradientStops(): string | null {
  const source = window
    .getComputedStyle(document.documentElement)
    .getPropertyValue("--nuvio-focus-ring-gradient")
    .trim();
  if (source !== cachedGradientSource) {
    cachedGradientSource = source;
    const open = source.indexOf("(");
    const firstComma = source.indexOf(",", open);
    const close = source.lastIndexOf(")");
    cachedGradientStops =
      source.startsWith("linear-gradient(") && firstComma > open && close > firstComma
        ? source.slice(firstComma + 1, close).trim()
        : null;
  }
  return cachedGradientStops;
}

function focusRingLoop() {
  updateFocusRing();
  focusRingFrame = controllerState.isNavigationActive
    ? requestAnimationFrame(focusRingLoop)
    : 0;
}

function startFocusRingLoop() {
  if (focusRingFrame === 0 && controllerState.isNavigationActive) {
    focusRingFrame = requestAnimationFrame(focusRingLoop);
  }
}

function syncDomFlags() {
  const root = document.documentElement;
  root.dataset.controllerActive = controllerState.isControllerActive ? "true" : "false";
  root.dataset.navActive = controllerState.isNavigationActive ? "true" : "false";
  // Hide the pointer while navigating non-pointer input (`applyNavigationCursor`).
  root.style.cursor = controllerState.isNavigationActive ? "none" : "";
  if (controllerState.isNavigationActive) startFocusRingLoop();
  else updateFocusRing();
}

export function notifyControllerInput(): boolean {
  notifyNavigationInput();
  const transitioned = !controllerState.isControllerActive;
  if (transitioned) {
    controllerState.isControllerActive = true;
    syncDomFlags();
  }
  return transitioned;
}

export function notifyNavigationInput(): boolean {
  const transitioned = !controllerState.isNavigationActive;
  if (transitioned) {
    controllerState.isNavigationActive = true;
    syncDomFlags();
  }
  return transitioned;
}

export function notifyMouseOrKeyboardInput() {
  if (!controllerState.isControllerActive && !controllerState.isNavigationActive) return;
  controllerState.isControllerActive = false;
  controllerState.isNavigationActive = false;
  syncDomFlags();
}

export function forceDeactivateController() {
  controllerState.isControllerActive = false;
  controllerState.isNavigationActive = false;
  syncDomFlags();
}

export function updateConnectedCount(count: number) {
  controllerState.connectedControllerCount = count;
  if (count === 0 && controllerState.isControllerActive) forceDeactivateController();
}

export function updateControllerScreenContext(context: ControllerScreenContext) {
  controllerState.screenContext = context;
}

export function registerControllerShellHandlers(handlers: ControllerShellHandlers) {
  shellHandlers = handlers;
}

function spatialDirection(direction: ControllerDirection): SpatialDirection {
  return (
    {
      up: "ArrowUp",
      down: "ArrowDown",
      left: "ArrowLeft",
      right: "ArrowRight",
    } as const
  )[direction];
}

function normalizeButton(button: string): XboxButton | null {
  const normalized = button.toLowerCase().replace(/[_\s-]/g, "");
  switch (normalized) {
    case "a":
    case "b":
    case "x":
    case "y":
    case "lb":
    case "rb":
    case "lt":
    case "rt":
    case "ls":
    case "rs":
    case "dpadup":
    case "dpaddown":
    case "dpadleft":
    case "dpadright":
    case "view":
    case "menu":
      return normalized;
    default:
      return null;
  }
}

function handleNavigate(direction: ControllerDirection): boolean {
  const before = document.activeElement;
  if (spatialNavigate(spatialDirection(direction), !controllerState.isNavigationActive)) {
    // `focusNodeInternal` plays the navigate sound only when the focus actually moves.
    if (document.activeElement !== before) playControllerNavigate();
    return true;
  }
  if (!hasOpenDialog() && (direction === "up" || direction === "down")) {
    return spatialScrollPage(direction === "down");
  }
  return false;
}

/**
 * Controller B: from the navigation rail it returns to the content
 * (`ControllerFocusEngine.kt:1455-1470`); otherwise it runs the same back handler as Escape, the
 * top of the `PlatformBackHandler` stack or the app-level back
 * (`PlatformKeyboardNavigation.desktop.kt:266-271`, `DesktopBackHandlerTest`).
 */
function handleBack(): boolean {
  if (isFocusInNavigationZone()) {
    return toggleNavigationZoneFocus();
  }
  const back = currentEscapeHandler();
  if (!back) return false;
  back();
  return true;
}

function handleButton(button: XboxButton): boolean {
  switch (button) {
    case "dpadup":
      return handleNavigate("up");
    case "dpaddown":
      return handleNavigate("down");
    case "dpadleft":
      return handleNavigate("left");
    case "dpadright":
      return handleNavigate("right");
    case "a":
      playControllerSelect();
      return activateSpatialFocus();
    case "b":
      playControllerBack();
      return handleBack();
    case "x": {
      // The focused item's secondary action (`onSecondaryAction`, e.g. the poster long press of
      // `PosterLift.kt:238`), which the port's items expose as their context menu.
      const active = document.activeElement;
      if (active instanceof HTMLElement && active !== document.body) {
        if (active.hasAttribute("data-controller-secondary-action")) {
          active.dispatchEvent(
            new CustomEvent("nuvio-secondary-action", { bubbles: true, cancelable: true }),
          );
          return true;
        }
        const rect = active.getBoundingClientRect();
        const menu = new MouseEvent("contextmenu", {
          bubbles: true,
          cancelable: true,
          clientX: rect.left + rect.width / 2,
          clientY: rect.top + rect.height / 2,
        });
        active.dispatchEvent(menu);
        if (menu.defaultPrevented) return true;
      }
      return shellHandlers.onActionX?.() ?? false;
    }
    case "y":
      if (focusVisibleTextInput()) {
        playControllerSelect();
        return true;
      }
      return shellHandlers.onActionY?.() ?? false;
    case "lb":
      return shellHandlers.onBumperLeft?.() ?? false;
    case "rb":
      return shellHandlers.onBumperRight?.() ?? false;
    // `ControllerFocusEngine.kt:1508-1521`: LT pages up, RT pages down.
    case "lt":
      return spatialTriggerPage(true);
    case "rt":
      return spatialTriggerPage(false);
    // `ControllerFocusEngine.kt:1522-1535`: View toggles the rail; Menu runs the app's
    // `onOpenNavigation` and falls back to the toggle when it does not handle it.
    case "view":
      return toggleNavigationZoneFocus();
    case "menu":
      return (shellHandlers.onMenuButton?.() ?? false) || toggleNavigationZoneFocus();
    case "ls":
    case "rs":
      return false;
  }
}

function handleControllerEvent(event: ControllerEvent): boolean {
  switch (event.type) {
    case "navigate":
      return handleNavigate(event.direction);
    case "buttonPressed":
      return handleButton(normalizeButton(event.button) ?? "ls");
    case "buttonReleased":
      return false;
    case "analogScroll":
      return spatialAnalogScroll(event.dx, event.dy);
  }
}

/** `ControllerManager.dispatchEvent` (`ControllerModels.kt:202-217`). */
export function dispatchControllerEvent(event: ControllerEvent) {
  const wokeUp =
    event.type === "buttonReleased"
      ? false
      : event.type === "analogScroll"
        ? (event.dx !== 0 || event.dy !== 0) && notifyControllerInput()
        : notifyControllerInput();
  if (wokeUp && event.type === "navigate") {
    ensureValidFocus();
  }
  handleControllerEvent(event);
}

export function dispatchKeyboardNavigation(direction: ControllerDirection): boolean {
  const before = document.activeElement;
  const handled = spatialNavigate(spatialDirection(direction), !controllerState.isNavigationActive);
  if (handled) {
    notifyNavigationInput();
    if (document.activeElement !== before) playControllerNavigate();
  }
  return handled;
}

export function dispatchKeyboardSelect(): boolean {
  if (!controllerState.isNavigationActive) return false;
  if (!(document.activeElement instanceof HTMLElement) || document.activeElement === document.body) {
    return false;
  }
  notifyNavigationInput();
  playControllerSelect();
  return activateSpatialFocus();
}

export function dispatchKeyboardShortcut(button: XboxButton): boolean {
  notifyNavigationInput();
  return handleButton(button);
}

/** `PLAYER_SEEK_STEP_MS` / `PLAYER_VOLUME_STEP` (`PlayerScreenRuntimeUi.kt:1382-1399`), as `controller.rs`. */
const PLAYER_SEEK_STEP_MS = 10_000;
const PLAYER_VOLUME_STEP_POINTS = 5;

/**
 * With the player open and the app window holding key focus, Space / Enter toggle playback and the
 * arrows seek ±10 s or change the volume (`PlatformKeyboardNavigation.desktop.kt:286-293,331-343`).
 * The player's own controls page handles the keys when it has focus.
 */
function handlePlayerKey(event: KeyboardEvent): void {
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  const command = (body: Record<string, unknown>) =>
    invoke("player_command", { command: body }).catch(() => undefined);
  if (event.key === " " || event.key === "Enter") {
    event.preventDefault();
    void invoke<{ paused?: boolean }>("player_command", { command: { type: "snapshot" } })
      .then((snapshot) => command({ type: "setPaused", paused: !snapshot?.paused }))
      .catch(() => undefined);
    return;
  }
  const arrows: Record<string, Record<string, unknown>> = {
    ArrowLeft: { type: "seekBy", offsetMs: -PLAYER_SEEK_STEP_MS },
    ArrowRight: { type: "seekBy", offsetMs: PLAYER_SEEK_STEP_MS },
    ArrowUp: { type: "adjustVolume", delta: PLAYER_VOLUME_STEP_POINTS },
    ArrowDown: { type: "adjustVolume", delta: -PLAYER_VOLUME_STEP_POINTS },
  };
  const body = arrows[event.key];
  if (!body) return;
  event.preventDefault();
  notifyNavigationInput();
  playControllerNavigate();
  void command(body);
}

const IS_MAC = typeof navigator !== "undefined" && navigator.userAgent.includes("Macintosh");

/**
 * `KeyEvent.navigationShortcut` (`PlatformKeyboardNavigation.desktop.kt:179-191`): Ctrl+Tab /
 * Ctrl+Shift+Tab = RB / LB, Ctrl+K = Y (Search), Ctrl+B = Menu (Cmd on macOS, never with Shift),
 * the Menu key or Shift+F10 = X outside text fields; nothing with Alt or AltGr.
 */
function keyboardShortcut(event: KeyboardEvent, mac: boolean): XboxButton | null {
  if (event.altKey || event.getModifierState?.("AltGraph")) return null;
  if (event.ctrlKey && event.key === "Tab") return event.shiftKey ? "lb" : "rb";
  if (!event.shiftKey && (event.ctrlKey || (mac && event.metaKey))) {
    if (event.code === "KeyK") return "y";
    if (event.code === "KeyB") return "menu";
  }
  if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
    if (isTextInput(document.activeElement)) return null;
    return "x";
  }
  return null;
}

function onKeyDown(event: KeyboardEvent) {
  if (event.defaultPrevented) return;
  const isPlayer = controllerState.screenContext.screenType === "Player";
  // Shortcuts belong to playback inside the player (`PlatformKeyboardNavigation.desktop.kt:298-303`).
  if (isPlayer) {
    handlePlayerKey(event);
    return;
  }
  const shortcut = keyboardShortcut(event, IS_MAC);
  if (shortcut && dispatchKeyboardShortcut(shortcut)) {
    event.preventDefault();
    return;
  }
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  if (event.key === "Enter") {
    if (isFocusBehindActiveScope()) {
      event.preventDefault();
      return;
    }
    if (isTextInput(document.activeElement)) return;
    if (dispatchKeyboardSelect()) event.preventDefault();
    return;
  }
  // `PlatformKeyboardNavigation.desktop.kt:312-316`: Tab only switches to navigation mode and lets
  // the native focus order move on from the focused element.
  if (event.key === "Tab") {
    notifyNavigationInput();
    return;
  }
  const direction: ControllerDirection | null =
    event.key === "ArrowUp"
      ? "up"
      : event.key === "ArrowDown"
        ? "down"
        : event.key === "ArrowLeft"
          ? "left"
          : event.key === "ArrowRight"
            ? "right"
            : null;
  if (!direction) return;
  // `PlatformKeyboardNavigation.desktop.kt:326-329`: a text field keeps the horizontal and the
  // modified arrows; plain Up/Down navigate away from it.
  const horizontal = direction === "left" || direction === "right";
  if ((horizontal || event.shiftKey) && isTextInput(document.activeElement)) return;
  if (dispatchKeyboardNavigation(direction)) {
    event.preventDefault();
    return;
  }
  // `PlatformKeyboardNavigation.desktop.kt:356-361` / `ControllerFocusEngine.kt:2221-2235`: with
  // no target the key is consumed and focus stays where it is; Up/Down scroll the page.
  notifyNavigationInput();
  if (direction === "up" || direction === "down") {
    spatialScrollPage(direction === "down");
  }
  event.preventDefault();
}

/**
 * Installs controller event listeners, pointer deactivation and keyboard routing
 * (`PlatformKeyboardNavigation.desktop.kt:220-343`).
 */
export function startControllerNavigation(): () => void {
  void ensureControllerSoundLoaded();
  let disposed = false;
  const stops: Array<() => void> = [];
  void listen<ControllerEvent>("controller-event", (event) => {
    dispatchControllerEvent(event.payload);
  })
    .then((unlisten) => {
      if (disposed) unlisten();
      else stops.push(unlisten);
    })
    .catch((failure) => console.warn("controller listener failed", failure));
  void listen<{ count: number }>("controller-connected", (event) => {
    updateConnectedCount(event.payload.count);
  })
    .then((unlisten) => {
      if (disposed) unlisten();
      else stops.push(unlisten);
    })
    .catch((failure) => console.warn("controller connection listener failed", failure));

  let lastPointerX: number | null = null;
  let lastPointerY: number | null = null;
  const onPointer = (event: Event) => {
    if (event.type === "pointermove" && event instanceof PointerEvent) {
      if (event.clientX === lastPointerX && event.clientY === lastPointerY) return;
      lastPointerX = event.clientX;
      lastPointerY = event.clientY;
    }
    notifyMouseOrKeyboardInput();
  };
  // `DesktopKeyboardShortcutHost` (`DesktopKeyboardShortcutHost.kt:26-45`): Escape is observed
  // before any focused element, like the AWT dispatcher in front of Compose.
  const onEscapeKey = createEscapeKeyListener();
  window.addEventListener("keydown", onEscapeKey, true);
  const onFocusIn = (event: FocusEvent) => noteFocusIn(event.target);
  document.addEventListener("focusin", onFocusIn, true);
  window.addEventListener("keydown", onKeyDown);
  window.addEventListener("pointermove", onPointer, { passive: true });
  window.addEventListener("pointerdown", onPointer, { passive: true });
  window.addEventListener("wheel", onPointer, { passive: true });
  syncDomFlags();
  return () => {
    if (focusRingFrame !== 0) {
      cancelAnimationFrame(focusRingFrame);
      focusRingFrame = 0;
    }
    focusRingElement?.remove();
    focusRingElement = null;
    disposed = true;
    for (const stop of stops) stop();
    window.removeEventListener("keydown", onEscapeKey, true);
    document.removeEventListener("focusin", onFocusIn, true);
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("pointermove", onPointer);
    window.removeEventListener("pointerdown", onPointer);
    window.removeEventListener("wheel", onPointer);
    forceDeactivateController();
  };
}

/** `buildContextHints` (`ControllerHintToolbar.kt:131-257`). */
export function buildControllerHints(context: ControllerScreenContext): ControllerHintItem[] {
  const filters = (items: ControllerHintItem[]) =>
    items.filter((item) => item.glyph !== "A" && item.glyph !== "DPad" && item.glyph !== "LS");
  if (context.customHints && context.customHints.length > 0) {
    return filters(context.customHints);
  }
  if (hasOpenDialog() || context.screenType === "Modal" || context.screenType === "ModalOverlay") {
    return [{ glyph: "B", actionLabel: context.backLabel ?? "Close" }];
  }
  const x = context.secondaryActionLabel?.trim() || null;
  const y = context.tertiaryActionLabel?.trim() || null;
  switch (context.screenType) {
    case "ProfileSelection":
      return filters([
        ...(x ? [{ glyph: "X" as const, actionLabel: x }] : []),
        ...(context.canNavigateBack ? [{ glyph: "B" as const, actionLabel: "Back" }] : []),
      ]);
    case "Home":
      return [
        { glyph: "Y", actionLabel: y ?? "Search" },
        { glyph: "LB_RB", actionLabel: "Tabs" },
        { glyph: "Menu", actionLabel: "Navigation" },
      ];
    case "Search":
      return [
        { glyph: "X", actionLabel: x ?? "Clear Search" },
        { glyph: "Y", actionLabel: y ?? "Focus Search" },
        { glyph: "LB_RB", actionLabel: "Tabs" },
        { glyph: "Menu", actionLabel: "Navigation" },
        { glyph: "B", actionLabel: context.backLabel ?? "Back" },
      ];
    case "Library":
      return [
        ...(x ? [{ glyph: "X" as const, actionLabel: x }] : []),
        { glyph: "Y", actionLabel: y ?? "Search" },
        { glyph: "LB_RB", actionLabel: context.seasonsOrTabsLabel ?? "Tabs" },
        { glyph: "Menu", actionLabel: "Navigation" },
        { glyph: "B", actionLabel: context.backLabel ?? "Back" },
      ];
    case "Settings":
      return [
        ...(x ? [{ glyph: "X" as const, actionLabel: x }] : []),
        { glyph: "LB_RB", actionLabel: "Tabs" },
        { glyph: "Menu", actionLabel: "Navigation" },
        { glyph: "B", actionLabel: context.canNavigateBack ? "Back" : "Menu" },
      ];
    case "WatchParty":
    case "Downloads":
      return [
        {
          glyph: "B",
          actionLabel: context.canNavigateBack ? t("action_back") : t("action_close"),
        },
      ];
    case "Catalog":
      return [
        ...(x ? [{ glyph: "X" as const, actionLabel: x }] : []),
        ...(context.hasSeasonsOrTabs
          ? [{ glyph: "LB_RB" as const, actionLabel: context.seasonsOrTabsLabel ?? "Switch Folder" }]
          : []),
        { glyph: "Menu", actionLabel: "Navigation" },
        { glyph: "B", actionLabel: "Back" },
      ];
    case "Details":
      return [
        ...(x ? [{ glyph: "X" as const, actionLabel: x }] : []),
        ...(y ? [{ glyph: "Y" as const, actionLabel: y }] : []),
        ...(context.hasSeasonsOrTabs
          ? [{ glyph: "LB_RB" as const, actionLabel: context.seasonsOrTabsLabel ?? "Season" }]
          : []),
        { glyph: "B", actionLabel: "Back" },
      ];
    case "Streams":
      return [
        { glyph: "X", actionLabel: x ?? "Options" },
        { glyph: "Y", actionLabel: y ?? "Reload" },
        ...(context.hasSeasonsOrTabs
          ? [{ glyph: "LB_RB" as const, actionLabel: "Addon Filter" }]
          : []),
        { glyph: "B", actionLabel: "Back" },
      ];
    case "Player":
      return [
        { glyph: "LB_RB", actionLabel: "Seek 10s" },
        { glyph: "X", actionLabel: "Audio" },
        { glyph: "Y", actionLabel: "Subtitles" },
        { glyph: "Menu", actionLabel: "Episodes / Info" },
        { glyph: "B", actionLabel: "Back" },
      ];
  }
}
