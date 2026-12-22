/**
 * Pointer-based vertical drag-to-reorder helper for desktop settings lists.
 * Ports upstream `NuvioReorderableList` / `NuvioReorderSession` (`NuvioReorderableList.kt`):
 * - claims the pointer against ancestor drag-scroll actions so touch/pen/mouse drags on handles
 *   never scroll the enclosing list;
 * - anchors the dragged item's viewport offset across compact-mode collapse with a temporary tail
 *   spacer (`tailSpacePx = max(0, viewportBottom - draggedTop)`) and re-anchors on drop;
 * - tracks the pointer smoothly with elevation while movable sibling rows slide out of the way by
 *   the dragged row's exact height + gap;
 * - auto-scrolls near viewport edges once the pointer moves and commits the new slot once on drop.
 */
const POINTER_OWNERS_KEY = Symbol.for("nuvio.dragScrollPointerOwners");

function pointerOwners(): Map<number, object> {
  return ((globalThis as Record<symbol, Map<number, object> | undefined>)[POINTER_OWNERS_KEY] ??=
    new Map<number, object>());
}

function claimPointer(pointerId: number, owner: object) {
  const owners = pointerOwners();
  if (owners.get(pointerId) === undefined) owners.set(pointerId, owner);
}

function releasePointer(pointerId: number, owner: object) {
  const owners = pointerOwners();
  if (owners.get(pointerId) === owner) owners.delete(pointerId);
}

export type PointerReorderOptions = {
  event: PointerEvent;
  listEl: HTMLElement | null;
  itemSelector: string;
  startIndex: number;
  /** Optional predicate for slots the dragged item may pass over/drop onto (e.g. non-pinned). */
  canTarget?: (index: number) => boolean;
  onStart?: () => void;
  onOverChange?: (targetIndex: number | null) => void;
  onCommit: (fromIndex: number, toIndex: number) => void;
  onEnd: () => void;
};

const AUTO_SCROLL_EDGE_PX = 64;
const AUTO_SCROLL_MOVE_SLOP_PX = 4;

function findVerticalScroller(el: HTMLElement | null): HTMLElement | null {
  let node = el;
  while (node && node !== document.body && node !== document.documentElement) {
    const style = window.getComputedStyle(node);
    const overflowY = style.overflowY;
    if (
      (overflowY === "auto" || overflowY === "scroll") &&
      node.scrollHeight > node.clientHeight + 2
    ) {
      return node;
    }
    node = node.parentElement;
  }
  return null;
}

export function startPointerReorder(options: PointerReorderOptions) {
  const { event, listEl, itemSelector, startIndex, canTarget, onStart, onCommit, onEnd } = options;
  if (!listEl || event.isPrimary === false) return;
  const pointerType = event.pointerType || "mouse";
  if (pointerType === "mouse" && event.button !== 0) return;

  event.preventDefault();
  event.stopPropagation();

  const owner = {};
  const pointerId = event.pointerId;
  claimPointer(pointerId, owner);

  const captureEl =
    typeof Element !== "undefined" && event.currentTarget instanceof Element ? event.currentTarget : null;
  try {
    captureEl?.setPointerCapture?.(pointerId);
  } catch {
    // Synthetic or unit-test pointer events have no active OS pointer to capture.
  }

  const scroller = findVerticalScroller(listEl);
  const startPointerY = event.clientY;
  let lastClientY = event.clientY;
  let hasMoved = false;
  let currentOver = startIndex;
  let rafId = 0;
  let initialized = false;
  let finished = false;
  let didCompact = false;
  let tailSpacer: HTMLElement | null = null;

  // Measure pre-collapse anchor (`NuvioReorderSession.start`, `NuvioReorderableList.kt:60-69`).
  const preNodes = Array.from(listEl.querySelectorAll<HTMLElement>(itemSelector));
  const preDragged = preNodes[startIndex] ?? null;
  const preTop = preDragged ? preDragged.getBoundingClientRect().top : null;
  const preListHeight = listEl.getBoundingClientRect().height;
  const viewportBottom = scroller ? scroller.getBoundingClientRect().bottom : window.innerHeight;
  const tailSpacePx = preTop !== null ? Math.max(0, Math.round(viewportBottom - preTop)) : 0;

  document.body.style.userSelect = "none";
  document.body.style.cursor = "grabbing";
  onStart?.();

  let nodes: HTMLElement[] = [];
  let draggedNode: HTMLElement | null = null;
  let slotMids: number[] = [];
  let startScrollTop = scroller ? scroller.scrollTop : window.scrollY;
  let draggedHeight = 0;
  let stride = 0;
  let initialDraggedTop = 0;

  function getScrollTop(): number {
    return scroller ? scroller.scrollTop : window.scrollY;
  }

  function adjustScroll(delta: number): boolean {
    if (delta === 0) return false;
    const before = getScrollTop();
    if (scroller) {
      scroller.scrollTop = before + delta;
    } else {
      window.scrollBy(0, delta);
    }
    return getScrollTop() !== before;
  }

  function isTargetAllowed(index: number): boolean {
    return canTarget ? canTarget(index) : true;
  }

  function insertTailSpacer() {
    if (!listEl || tailSpacer || tailSpacePx <= 0 || typeof document.createElement !== "function") return;
    const spacer = document.createElement("div");
    spacer.setAttribute("aria-hidden", "true");
    spacer.style.height = `${tailSpacePx}px`;
    spacer.style.flex = "0 0 auto";
    spacer.style.pointerEvents = "none";
    if (scroller !== listEl && typeof listEl.insertAdjacentElement === "function") {
      listEl.insertAdjacentElement("afterend", spacer);
      tailSpacer = spacer;
    } else if (typeof listEl.appendChild === "function") {
      listEl.appendChild(spacer);
      tailSpacer = spacer;
    }
  }

  function initMetrics() {
    if (initialized || !listEl || finished) return;
    initialized = true;
    nodes = Array.from(listEl.querySelectorAll<HTMLElement>(itemSelector));
    draggedNode = nodes[startIndex] ?? null;
    if (!draggedNode) return;

    const postListHeight = listEl.getBoundingClientRect().height;
    didCompact = postListHeight < preListHeight - 1;
    if (didCompact && scroller) {
      insertTailSpacer();
    }

    // Re-anchor the dragged row to its pre-collapse viewport top (`NuvioReorderSession.applyPendingAnchor`).
    if (preTop !== null) {
      const postTop = draggedNode.getBoundingClientRect().top;
      const drift = postTop - preTop;
      if (Math.abs(drift) > 0.5) {
        adjustScroll(drift);
      }
    }

    startScrollTop = getScrollTop();
    const rects = nodes.map((n) => n.getBoundingClientRect());
    const draggedRect = rects[startIndex];
    draggedHeight = draggedRect.height;
    initialDraggedTop = draggedRect.top + startScrollTop;

    // Exact height + inter-item gap vacated by the dragged row.
    let gap = 0;
    if (startIndex < rects.length - 1) {
      gap = Math.max(0, rects[startIndex + 1].top - rects[startIndex].bottom);
    } else if (startIndex > 0) {
      gap = Math.max(0, rects[startIndex].top - rects[startIndex - 1].bottom);
    }
    stride = draggedHeight + gap;

    slotMids = rects.map((r) => r.top + r.height / 2 + startScrollTop);

    draggedNode.style.position = "relative";
    draggedNode.style.zIndex = "20";
    draggedNode.style.transition = "none";
    draggedNode.style.boxShadow = "0 8px 24px rgb(0 0 0 / 40%)";
    draggedNode.style.willChange = "transform";

    for (let i = 0; i < nodes.length; i += 1) {
      if (i === startIndex || !isTargetAllowed(i)) continue;
      nodes[i].style.transition = "transform 180ms cubic-bezier(0.2, 0, 0, 1)";
      nodes[i].style.willChange = "transform";
    }

    applyDragPosition(lastClientY);
  }

  function applyDragPosition(clientY: number) {
    if (!draggedNode || nodes.length === 0) return;
    const scrollDelta = getScrollTop() - startScrollTop;
    const dy = clientY - startPointerY + scrollDelta;
    draggedNode.style.transform = `translate3d(0, ${dy}px, 0)`;

    // Match `sh.calvin.reorderable`: swap when the leading edge of the dragged row crosses a
    // sibling's midpoint, which handles both equal-height and variable-height rows cleanly.
    const draggedTopDoc = initialDraggedTop + dy;
    const draggedBottomDoc = draggedTopDoc + draggedHeight;
    let target = startIndex;
    if (dy > 0) {
      for (let i = startIndex + 1; i < slotMids.length; i += 1) {
        if (!isTargetAllowed(i)) break;
        if (draggedBottomDoc > slotMids[i]) target = i;
      }
    } else if (dy < 0) {
      for (let i = startIndex - 1; i >= 0; i -= 1) {
        if (!isTargetAllowed(i)) break;
        if (draggedTopDoc < slotMids[i]) target = i;
      }
    }

    currentOver = target;

    for (let i = 0; i < nodes.length; i += 1) {
      if (i === startIndex || !isTargetAllowed(i)) continue;
      let shift = 0;
      if (startIndex < target && i > startIndex && i <= target) {
        shift = -stride;
      } else if (startIndex > target && i >= target && i < startIndex) {
        shift = stride;
      }
      nodes[i].style.transform = shift === 0 ? "" : `translate3d(0, ${shift}px, 0)`;
    }
  }

  function tickAutoScroll() {
    if (finished) return;
    if (initialized && hasMoved) {
      let delta = 0;
      if (scroller) {
        const rect = scroller.getBoundingClientRect();
        if (lastClientY < rect.top + AUTO_SCROLL_EDGE_PX) {
          delta = -Math.ceil(((rect.top + AUTO_SCROLL_EDGE_PX - lastClientY) / AUTO_SCROLL_EDGE_PX) * 14);
        } else if (lastClientY > rect.bottom - AUTO_SCROLL_EDGE_PX) {
          delta = Math.ceil(((lastClientY - (rect.bottom - AUTO_SCROLL_EDGE_PX)) / AUTO_SCROLL_EDGE_PX) * 14);
        }
      } else {
        const vh = window.innerHeight;
        if (lastClientY < AUTO_SCROLL_EDGE_PX) {
          delta = -Math.ceil(((AUTO_SCROLL_EDGE_PX - lastClientY) / AUTO_SCROLL_EDGE_PX) * 14);
        } else if (lastClientY > vh - AUTO_SCROLL_EDGE_PX) {
          delta = Math.ceil(((lastClientY - (vh - AUTO_SCROLL_EDGE_PX)) / AUTO_SCROLL_EDGE_PX) * 14);
        }
      }
      if (delta !== 0 && adjustScroll(delta)) {
        applyDragPosition(lastClientY);
      }
    }
    rafId = requestAnimationFrame(tickAutoScroll);
  }

  function onPointerMove(moveEvent: PointerEvent) {
    if (moveEvent.pointerId !== pointerId || finished) return;
    moveEvent.preventDefault();
    lastClientY = moveEvent.clientY;
    if (!hasMoved && Math.abs(lastClientY - startPointerY) >= AUTO_SCROLL_MOVE_SLOP_PX) {
      hasMoved = true;
    }
    if (!initialized) initMetrics();
    applyDragPosition(lastClientY);
  }

  function finish(upEvent: PointerEvent, commit: boolean) {
    if (upEvent.pointerId !== pointerId || finished) return;
    finished = true;
    const dropAnchorTop = draggedNode ? draggedNode.getBoundingClientRect().top : null;
    const dropIndex = commit ? currentOver : startIndex;
    const shouldReanchor = didCompact && dropAnchorTop !== null;
    cleanup();
    if (commit && currentOver !== startIndex) {
      onCommit(startIndex, currentOver);
    }
    onEnd();
    // Keep the dropped item at its visual drop position after compact mode expands back
    // (`NuvioReorderableList.kt:109-116`).
    if (shouldReanchor && listEl) {
      const targetTop = dropAnchorTop;
      void Promise.resolve().then(() => {
        const afterNodes = Array.from(listEl.querySelectorAll<HTMLElement>(itemSelector));
        const dropped = afterNodes[dropIndex];
        if (!dropped) return;
        const drift = dropped.getBoundingClientRect().top - targetTop;
        if (Math.abs(drift) > 0.5) {
          adjustScroll(drift);
        }
      });
    }
  }

  function onPointerUp(upEvent: PointerEvent) {
    finish(upEvent, true);
  }

  function onPointerCancel(cancelEvent: PointerEvent) {
    finish(cancelEvent, false);
  }

  function cleanup() {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
    releasePointer(pointerId, owner);
    try {
      if (captureEl?.hasPointerCapture?.(pointerId)) {
        captureEl.releasePointerCapture(pointerId);
      }
    } catch {
      // Ignore release errors when the handle unmounted or pointer was synthetic.
    }
    if (tailSpacer) {
      tailSpacer.remove();
      tailSpacer = null;
    }
    for (const node of nodes) {
      node.style.position = "";
      node.style.zIndex = "";
      node.style.transition = "";
      node.style.transform = "";
      node.style.boxShadow = "";
      node.style.willChange = "";
    }
    document.body.style.userSelect = "";
    document.body.style.cursor = "";
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerCancel);
  }

  window.addEventListener("pointermove", onPointerMove);
  window.addEventListener("pointerup", onPointerUp);
  window.addEventListener("pointercancel", onPointerCancel);

  // Svelte flushes `onStart` state (e.g. compact mode) in a microtask before the browser paints.
  // Anchoring right after that flush avoids any un-anchored flash frame and readies immediate moves.
  void Promise.resolve().then(() => {
    initMetrics();
    if (!finished) {
      rafId = requestAnimationFrame(tickAutoScroll);
    }
  });
}
