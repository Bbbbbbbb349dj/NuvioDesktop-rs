// `posterCardClickable`'s `onLongClick`: a primary press held for the desktop long-press
// timeout (500 ms) without moving past the touch slop, or a secondary click (`secondaryClick`).
// The click that ends a long press is swallowed so the card does not open as well.

const LONG_PRESS_TIMEOUT_MS = 500;
const TOUCH_SLOP_PX = 8;

export type PosterLongPress = ((element: HTMLElement) => void) | null | undefined;

export function posterLongPress(node: HTMLElement, handler: PosterLongPress) {
  let current = handler;
  let timer = 0;
  let origin: { x: number; y: number } | null = null;
  let swallowClick = false;

  const cancel = () => {
    if (timer) clearTimeout(timer);
    timer = 0;
    origin = null;
  };
  const fire = () => {
    cancel();
    swallowClick = true;
    current?.(node);
  };
  const onPointerDown = (event: PointerEvent) => {
    if (!current || event.button !== 0) return;
    swallowClick = false;
    origin = { x: event.clientX, y: event.clientY };
    timer = window.setTimeout(fire, LONG_PRESS_TIMEOUT_MS);
  };
  const onPointerMove = (event: PointerEvent) => {
    if (!origin) return;
    if (Math.hypot(event.clientX - origin.x, event.clientY - origin.y) > TOUCH_SLOP_PX) cancel();
  };
  const onClick = (event: MouseEvent) => {
    if (!swallowClick) return;
    swallowClick = false;
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  const onContextMenu = (event: MouseEvent) => {
    if (!current) return;
    event.preventDefault();
    cancel();
    current(node);
  };

  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("pointermove", onPointerMove);
  node.addEventListener("pointerup", cancel);
  node.addEventListener("pointerleave", cancel);
  node.addEventListener("pointercancel", cancel);
  node.addEventListener("click", onClick, true);
  node.addEventListener("contextmenu", onContextMenu);
  return {
    update(next: PosterLongPress) {
      current = next;
    },
    destroy() {
      cancel();
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("pointermove", onPointerMove);
      node.removeEventListener("pointerup", cancel);
      node.removeEventListener("pointerleave", cancel);
      node.removeEventListener("pointercancel", cancel);
      node.removeEventListener("click", onClick, true);
      node.removeEventListener("contextmenu", onContextMenu);
    },
  };
}
