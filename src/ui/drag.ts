import { useRef, type KeyboardEvent, type PointerEvent } from "react";
import { clamp, nudge, type Scale } from "../lib/scale";
import { useDesk } from "../lib/store";

interface Options {
  axis: "x" | "y";
  value: number;
  /** Decides how far an arrow key moves. Hold Shift for a finer step. */
  scale: Scale;
  /** Where a double-click returns to. Leave out if there is no neutral point. */
  neutral?: number;
  disabled?: boolean;
  onChange(value: number): void;
}

const DIRECTIONS: Record<string, 1 | -1> = {
  ArrowUp: 1,
  ArrowRight: 1,
  ArrowDown: -1,
  ArrowLeft: -1,
};

/**
 * Makes an element behave as a slider. Dragging is relative: touching a control
 * never makes it jump, which matters when it is feeding a PA. Hold Shift for
 * fine control. After a dropout or with another song it has to be taken hold of again.
 */
export function useSlide({ axis, value, scale, neutral, disabled, onChange }: Options) {
  const drag = useRef<{ at: number; value: number; grip: number } | undefined>(undefined);
  const desk = useDesk();
  const position = (event: PointerEvent) => (axis === "x" ? event.clientX : -event.clientY);

  return {
    role: "slider" as const,
    tabIndex: disabled ? -1 : 0,
    "aria-disabled": disabled || undefined,
    "aria-orientation": axis === "x" ? ("horizontal" as const) : ("vertical" as const),
    "aria-valuemin": 0,
    "aria-valuemax": 100,
    "aria-valuenow": Math.round(value * 100),
    onPointerDown(event: PointerEvent<HTMLElement>) {
      if (disabled || event.button !== 0) return;
      event.currentTarget.setPointerCapture(event.pointerId);
      drag.current = { at: position(event), value, grip: desk.grip };
    },
    onPointerMove(event: PointerEvent<HTMLElement>) {
      if (disabled || drag.current?.grip !== desk.grip) drag.current = undefined;
      if (!drag.current) return;
      const box = event.currentTarget.getBoundingClientRect();
      const length = axis === "x" ? box.width : box.height;
      if (!length) return;
      const now = position(event);
      const moved = ((now - drag.current.at) / length) * (event.shiftKey ? 0.2 : 1);
      const next = clamp(drag.current.value + moved, 0, 1);
      drag.current = { ...drag.current, at: now, value: next };
      onChange(next);
    },
    onPointerUp: () => void (drag.current = undefined),
    onPointerCancel: () => void (drag.current = undefined),
    onLostPointerCapture: () => void (drag.current = undefined),
    onDoubleClick() {
      if (!disabled && neutral !== undefined) onChange(neutral);
    },
    onKeyDown(event: KeyboardEvent) {
      if (disabled) return;
      const direction = DIRECTIONS[event.key];
      if (!direction) return;
      event.preventDefault();
      onChange(nudge(scale, value, direction, event.shiftKey));
    },
  };
}
