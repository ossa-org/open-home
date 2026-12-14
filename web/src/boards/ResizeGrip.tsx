import { Scaling } from "lucide-react";
import { useRef, type PointerEvent } from "react";
import type { WidgetSize } from "../types";
import { sizeAfter, sizeNear } from "./arrange";
import { GAP, SPANS } from "./layout";

const SLACK = 5;

type ResizeGripProps = {
  label: string;
  size: WidgetSize;
  sizes: WidgetSize[];
  cell: number;
  onChange: (size: WidgetSize, isDone: boolean) => void;
};

/** The corner that gives a widget another size. A tap takes the next one. */
export function ResizeGrip({ label, size, sizes, cell, onChange }: ResizeGripProps) {
  const hold = useRef<{ x: number; y: number; from: WidgetSize; moved: boolean }>(undefined);

  const onMove = (event: PointerEvent) => {
    const { current } = hold;
    if (!current) {
      return;
    }
    const [right, down] = [event.clientX - current.x, event.clientY - current.y];
    current.moved ||= Math.hypot(right, down) > SLACK;
    const [width, height] = SPANS[current.from];
    const next = current.moved && sizeNear(sizes, width + right / (cell + GAP), height + down / (cell + GAP));
    if (next && next !== size) {
      onChange(next, false);
    }
  };

  return (
    <button
      type="button"
      className="absolute grid size-6 place-items-center rounded-full bg-ink text-paper after:absolute after:-inset-2 -right-1.5 -bottom-1.5 cursor-nwse-resize touch-none"
      aria-label={label}
      title={label}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
        hold.current = { x: event.clientX, y: event.clientY, from: size, moved: false };
      }}
      onPointerMove={onMove}
      onPointerCancel={() => {
        hold.current = undefined;
        onChange(size, true);
      }}
      onClick={() => {
        const isDrag = hold.current?.moved ?? false;
        hold.current = undefined;
        onChange(isDrag ? size : sizeAfter(sizes, size), true);
      }}
    >
      <Scaling size={13} strokeWidth={2.5} />
    </button>
  );
}
