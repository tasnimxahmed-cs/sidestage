import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { move } from "../lib/setlist";

const STEPS: Record<string, 1 | -1> = { ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1 };
/** How near to the edge of a long list it begins to scroll, and how far in each frame. */
const EDGE = 40;
const SCROLL = 9;

/**
 * Puts a list of boxes of one size in another order, by dragging their handles or with the arrow keys. While dragging, the
 * others already make room, but only letting go changes anything. Escape cancels.
 */
export function useReorder(order: number[], onMove: (order: number[]) => void) {
  const scroller = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<{ id: number; order: number[] }>();
  const stop = useRef<() => void>(undefined);
  const focus = useRef<number>(undefined);

  useEffect(() => () => stop.current?.(), []);
  // The browser drops the focus from a box that it moves.
  useLayoutEffect(() => {
    if (focus.current === undefined) return;
    scroller.current?.querySelector<HTMLElement>(`[data-id="${focus.current}"] [data-handle]`)?.focus();
    focus.current = undefined;
  }, [order]);

  /** The place whose middle is nearest, so that past the end means last. */
  const placeAt = (x: number, y: number) => {
    const boxes = [...(scroller.current?.querySelectorAll("[data-id]") ?? [])].map((box) => box.getBoundingClientRect());
    const away = boxes.map((box) => Math.hypot(box.x + box.width / 2 - x, box.y + box.height / 2 - y));
    return away.indexOf(Math.min(...away));
  };

  const start = (id: number, first: PointerEvent) => {
    if (first.button !== 0 || !first.isPrimary) return;
    stop.current?.();
    let { clientX: x, clientY: y } = first;
    let now = order;
    let frame = 0;
    setDrag({ id, order });

    const follow = () => {
      const place = placeAt(x, y);
      if (place < 0 || now.indexOf(id) === place) return;
      now = move(now, id, place);
      setDrag({ id, order: now });
    };
    const scroll = () => {
      frame = requestAnimationFrame(scroll);
      const box = scroller.current;
      const edges = box?.getBoundingClientRect();
      if (!box || !edges) return;
      const before = box.scrollTop;
      if (y < edges.top + EDGE) box.scrollTop -= SCROLL;
      else if (y > edges.bottom - EDGE) box.scrollTop += SCROLL;
      if (box.scrollTop !== before) follow();
    };
    const moved = (event: globalThis.PointerEvent) => {
      if (event.pointerId !== first.pointerId) return;
      ({ clientX: x, clientY: y } = event);
      follow();
    };
    const finish = (keep: boolean) => {
      stop.current?.();
      if (keep && now !== order) onMove(now);
    };
    const up = (event: globalThis.PointerEvent) => event.pointerId === first.pointerId && finish(true);
    const cancel = (event: globalThis.PointerEvent) => event.pointerId === first.pointerId && finish(false);
    const key = (event: globalThis.KeyboardEvent) => event.key === "Escape" && finish(false);

    // On the window: the handle itself moves in the page, and would lose the pointer.
    window.addEventListener("pointermove", moved);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", key);
    frame = requestAnimationFrame(scroll);
    stop.current = () => {
      window.removeEventListener("pointermove", moved);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", key);
      cancelAnimationFrame(frame);
      stop.current = undefined;
      setDrag(undefined);
    };
  };

  return {
    scroller,
    order: drag?.order ?? order,
    dragged: drag?.id,
    handle: (id: number) => ({
      "data-handle": true,
      onPointerDown: (event: PointerEvent) => start(id, event),
      onKeyDown: (event: KeyboardEvent) => {
        const step = STEPS[event.key];
        if (!step) return;
        event.preventDefault();
        const place = order.indexOf(id) + step;
        if (place < 0 || place >= order.length) return;
        focus.current = id;
        onMove(move(order, id, place));
      },
    }),
  };
}
