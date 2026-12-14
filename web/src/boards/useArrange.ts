import { useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type RefObject } from "react";
import type { Widget } from "../types";
import { move } from "./widgets";

const HOLD_MS = 180;
const SLACK = 5;

type Spot = { x: number; y: number };
type Hold = { id: string; pointer: number; start: Spot; grip: Spot; at: Spot; element: HTMLElement; lifted: boolean; timer: number };

type ArrangeProps = {
  grid: RefObject<HTMLDivElement | null>;
  widgets: Widget[];
  slotOf: (id: string) => Spot;
  onChange: (widgets: Widget[], isDone: boolean) => void;
  onPick: (id: string) => void;
};

/**
 * Moves widgets by hand. A mouse lifts one at once and a finger after a moment, so a page can still
 * be scrolled. The others make room, and the arrow keys do the same for the one in focus.
 */
export function useArrange({ grid, widgets, slotOf, onChange, onPick }: ArrangeProps) {
  const [lifted, setLifted] = useState<string>();
  const hold = useRef<Hold>(undefined);
  const over = useRef<string>(undefined);
  const latest = useRef(widgets);
  latest.current = widgets;

  const follow = () => {
    const { current } = hold;
    if (current?.lifted) {
      const { element, at, grip } = current;
      const origin = grid.current?.getBoundingClientRect() ?? { left: 0, top: 0 };
      const slot = slotOf(current.id);
      element.style.translate = `${at.x - grip.x - origin.left - slot.x}px ${at.y - grip.y - origin.top - slot.y}px`;
    }
  };

  useLayoutEffect(follow);

  useLayoutEffect(() => {
    const element = grid.current;
    const keepStill = (event: TouchEvent) => hold.current?.lifted && event.preventDefault();
    element?.addEventListener("touchmove", keepStill, { passive: false });
    return () => element?.removeEventListener("touchmove", keepStill);
  }, [grid]);

  const lift = () => {
    if (hold.current) {
      hold.current.lifted = true;
      over.current = undefined;
      setLifted(hold.current.id);
      navigator.vibrate?.(8);
    }
  };

  const drop = () => {
    const { current } = hold;
    if (!current) {
      return;
    }
    window.clearTimeout(current.timer);
    hold.current = undefined;
    if (current.lifted) {
      current.element.style.translate = "";
      setLifted(undefined);
      onChange(latest.current, true);
    }
  };

  const handlers = (id: string) => ({
    onPointerDown: (event: PointerEvent<HTMLElement>) => {
      if (event.button !== 0 || hold.current) {
        return;
      }
      const element = event.currentTarget.closest<HTMLElement>("[data-widget]") ?? event.currentTarget;
      const box = element.getBoundingClientRect();
      const at = { x: event.clientX, y: event.clientY };
      event.currentTarget.setPointerCapture(event.pointerId);
      hold.current = {
        id,
        pointer: event.pointerId,
        start: at,
        grip: { x: at.x - box.left, y: at.y - box.top },
        at,
        element,
        lifted: false,
        timer: event.pointerType === "mouse" ? 0 : window.setTimeout(lift, HOLD_MS),
      };
    },
    onPointerMove: (event: PointerEvent<HTMLElement>) => {
      const { current } = hold;
      if (!current || current.pointer !== event.pointerId) {
        return;
      }
      current.at = { x: event.clientX, y: event.clientY };
      const way = Math.hypot(current.at.x - current.start.x, current.at.y - current.start.y);
      if (!current.lifted && way > SLACK) {
        if (event.pointerType === "mouse") {
          lift();
        } else {
          window.clearTimeout(current.timer);
        }
      }
      if (!current.lifted) {
        return;
      }
      follow();
      const under = document
        .elementsFromPoint(event.clientX, event.clientY)
        .map((element) => element.closest<HTMLElement>("[data-widget]"))
        .find((element) => element && element !== current.element && grid.current?.contains(element))?.dataset.widget;
      if (under !== over.current) {
        over.current = under;
        const to = latest.current.findIndex((widget) => widget.id === under);
        if (to >= 0) {
          onChange(move(latest.current, id, to), false);
        }
      }
    },
    onPointerUp: () => {
      const { current } = hold;
      const isTap = current && !current.lifted && Math.hypot(current.at.x - current.start.x, current.at.y - current.start.y) <= SLACK;
      drop();
      if (isTap) {
        onPick(id);
      }
    },
    onPointerCancel: drop,
    onContextMenu: (event: { preventDefault: () => void }) => event.preventDefault(),
    onKeyDown: (event: KeyboardEvent) => {
      const step = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[event.key];
      if (step) {
        event.preventDefault();
        const at = latest.current.findIndex((widget) => widget.id === id);
        onChange(move(latest.current, id, at + step), true);
      } else if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        onPick(id);
      }
    },
  });

  return { lifted, handlers };
}
