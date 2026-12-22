/**
 * Pointer-based vertical drag-to-reorder helper for desktop settings lists.
 * Matches Compose's `ReorderableLazyColumn`: the dragged row tracks the cursor
 * smoothly with elevation while sibling rows slide out of the way in real time.
 */

export type PointerReorderOptions = {
  event: PointerEvent;
  listEl: HTMLElement | null;
  itemSelector: string;
  startIndex: number;
  onStart?: () => void;
  onOverChange?: (targetIndex: number | null) => void;
  onCommit: (fromIndex: number, toIndex: number) => void;
  onEnd: () => void;
};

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
  const { event, listEl, itemSelector, startIndex, onStart, onCommit, onEnd } = options;
  if (event.button !== 0 || !listEl) return;

  event.preventDefault();
  event.stopPropagation();

  const pointerId = event.pointerId;
  const scroller = findVerticalScroller(listEl);
  const startPointerY = event.clientY;
  let lastClientY = event.clientY;
  let currentOver = startIndex;
  let rafId = 0;
  let finished = false;

  document.body.style.userSelect = "none";
  document.body.style.cursor = "grabbing";
  onStart?.();

  // Captured after 1 frame so compact-mode collapses (e.g. AddonsPage) settle first.
  let nodes: HTMLElement[] = [];
  let draggedNode: HTMLElement | null = null;
  let slotMids: number[] = [];
  let startScrollTop = scroller ? scroller.scrollTop : window.scrollY;
  let draggedHeight = 0;
  let stride = 0;
  let initialDraggedMid = 0;

  function getScrollTop(): number {
    return scroller ? scroller.scrollTop : window.scrollY;
  }

  function initMetrics() {
    if (!listEl || finished) return;
    nodes = Array.from(listEl.querySelectorAll<HTMLElement>(itemSelector));
    draggedNode = nodes[startIndex] ?? null;
    if (!draggedNode) return;

    startScrollTop = getScrollTop();
    const rects = nodes.map((n) => n.getBoundingClientRect());
    const draggedRect = rects[startIndex];
    draggedHeight = draggedRect.height;
    initialDraggedMid = draggedRect.top + draggedHeight / 2 + startScrollTop;

    // Measure spacing between rows (fallback to height + 8px).
    if (rects.length > 1) {
      const refIdx = startIndex < rects.length - 1 ? startIndex : startIndex - 1;
      stride = Math.max(draggedHeight, rects[refIdx + 1].top - rects[refIdx].top);
    } else {
      stride = draggedHeight;
    }

    slotMids = rects.map((r) => r.top + r.height / 2 + startScrollTop);

    draggedNode.style.position = "relative";
    draggedNode.style.zIndex = "20";
    draggedNode.style.transition = "none";
    draggedNode.style.boxShadow = "0 12px 32px rgb(0 0 0 / 50%)";
    draggedNode.style.willChange = "transform";

    for (let i = 0; i < nodes.length; i += 1) {
      if (i === startIndex) continue;
      nodes[i].style.transition = "transform 180ms cubic-bezier(0.2, 0, 0, 1)";
      nodes[i].style.willChange = "transform";
    }

    applyDragPosition(lastClientY);
  }

  function applyDragPosition(clientY: number) {
    if (!draggedNode || nodes.length === 0) return;
    const scrollDelta = getScrollTop() - startScrollTop;
    const dy = clientY - startPointerY + scrollDelta;
    draggedNode.style.transform = `translate3d(0, ${dy}px, 0) scale(1.015)`;

    const currentMidDoc = initialDraggedMid + dy;
    let target = startIndex;
    if (dy > 0) {
      for (let i = startIndex + 1; i < slotMids.length; i += 1) {
        if (currentMidDoc > slotMids[i]) target = i;
      }
    } else if (dy < 0) {
      for (let i = startIndex - 1; i >= 0; i -= 1) {
        if (currentMidDoc < slotMids[i]) target = i;
      }
    }

    currentOver = target;

    for (let i = 0; i < nodes.length; i += 1) {
      if (i === startIndex) continue;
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
    const edge = 64;
    let delta = 0;
    if (scroller) {
      const rect = scroller.getBoundingClientRect();
      if (lastClientY < rect.top + edge) {
        delta = -Math.ceil(((rect.top + edge - lastClientY) / edge) * 14);
      } else if (lastClientY > rect.bottom - edge) {
        delta = Math.ceil(((lastClientY - (rect.bottom - edge)) / edge) * 14);
      }
      if (delta !== 0) {
        scroller.scrollTop += delta;
        applyDragPosition(lastClientY);
      }
    } else {
      const vh = window.innerHeight;
      if (lastClientY < edge) {
        delta = -Math.ceil(((edge - lastClientY) / edge) * 14);
      } else if (lastClientY > vh - edge) {
        delta = Math.ceil(((lastClientY - (vh - edge)) / edge) * 14);
      }
      if (delta !== 0) {
        window.scrollBy(0, delta);
        applyDragPosition(lastClientY);
      }
    }
    rafId = requestAnimationFrame(tickAutoScroll);
  }

  function onPointerMove(moveEvent: PointerEvent) {
    if (moveEvent.pointerId !== pointerId) return;
    moveEvent.preventDefault();
    lastClientY = moveEvent.clientY;
    applyDragPosition(lastClientY);
  }

  function finish(upEvent: PointerEvent, commit: boolean) {
    if (upEvent.pointerId !== pointerId || finished) return;
    finished = true;
    cleanup();
    if (commit && currentOver !== startIndex) {
      onCommit(startIndex, currentOver);
    }
    onEnd();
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

  requestAnimationFrame(() => {
    initMetrics();
    if (!finished) {
      rafId = requestAnimationFrame(tickAutoScroll);
    }
  });
}
