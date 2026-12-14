import type { Widget, WidgetSize } from "../types";

export const GAP = 12;
export const CELL = 80;
const FEWEST = 4;
const MOST = 12;
const HEADING_ROWS = 0.5;

/** Width and height of each size, in cells. */
export const SPANS: Record<WidgetSize, [number, number]> = { mini: [2, 1], small: [2, 2], wide: [4, 2], large: [4, 4] };

/** A place on the board in cells. It can be a half, because everything is in the middle. */
export type Place = { x: number; y: number; width: number; height: number };

/** The place of every widget, where each part begins, and the parts with nothing in them. */
export type Places = { places: Map<string, Place>; empty: Place[]; tops: number[]; rows: number };

/** How many cells fit, and how large they are. On a phone there are always four. */
export function gridOf(width: number): { columns: number; cell: number } {
  const columns = Math.min(MOST, Math.max(FEWEST, Math.floor((width + GAP) / (CELL + GAP))));
  return { columns, cell: Math.min(CELL, (width - (columns - 1) * GAP) / columns) };
}

/**
 * Finds a place for every widget. They go in order, each to the first gap that takes it. A heading
 * begins a part of its own. Within a part every row is in the middle of the board, and what is lower
 * than its neighbours is in the middle of the row. While the board is edited an empty part has a row
 * to put something in.
 */
export function placesOf(widgets: Widget[], columns: number, isEditing = false): Places {
  const tops = [0];
  const empty: Place[] = [];
  const places = new Map<string, Place>();
  let top = 0;
  let part: Widget[] = [];
  const close = () => {
    if (isEditing && part.length === 0 && tops.length > 1) {
      empty.push({ x: 0, y: top, width: columns, height: 1 });
      top += 1;
      return;
    }
    const packed = pack(part, columns);
    for (const [id, place] of packed.places) {
      places.set(id, { ...place, y: place.y + top });
    }
    top += packed.height;
    part = [];
  };
  for (const widget of widgets) {
    if (widget.kind === "heading") {
      close();
      tops.push(top);
      places.set(widget.id, { x: 0, y: top, width: columns, height: HEADING_ROWS });
      top += HEADING_ROWS;
    } else {
      part.push(widget);
    }
  }
  close();
  return { places, empty, tops, rows: top };
}

function pack(widgets: Widget[], columns: number) {
  const places = new Map<string, Place>();
  const taken = new Set<string>();
  let bottom = 0;
  for (const { id, size } of widgets) {
    const [wide, height] = SPANS[size];
    const width = Math.min(wide, columns);
    const cells = (x: number, y: number) =>
      Array.from({ length: width * height }, (_, at) => `${x + (at % width)},${y + Math.floor(at / width)}`);
    let [x, y] = [0, 0];
    while (cells(x, y).some((cell) => taken.has(cell))) {
      [x, y] = x + width < columns ? [x + 1, y] : [0, y + 1];
    }
    cells(x, y).forEach((cell) => taken.add(cell));
    places.set(id, { x, y, width, height });
    bottom = Math.max(bottom, y + height);
  }
  return { places: new Map(balance([...places], columns / 2)), height: bottom };
}

type Entry = [string, Place];

/** Splits places where a straight line passes between them, across the board or down it. */
function partsOf(entries: Entry[], start: "x" | "y", size: "width" | "height"): Entry[][] {
  const parts: Entry[][] = [];
  let end = 0;
  for (const entry of entries.toSorted(([, left], [, right]) => left[start] - right[start])) {
    const place = entry[1];
    if (parts.length === 0 || place[start] >= end) {
      parts.push([]);
    }
    parts.at(-1)?.push(entry);
    end = Math.max(end, place[start] + place[size]);
  }
  return parts;
}

const middleOf = (entries: Entry[], start: "x" | "y", size: "width" | "height") =>
  (Math.min(...entries.map(([, place]) => place[start])) +
    Math.max(...entries.map(([, place]) => place[start] + place[size]))) /
  2;

/** Puts every row in the middle, then every stack in the middle of its row, and the same inside a stack. */
function balance(entries: Entry[], middle: number): Entry[] {
  const rows = partsOf(entries, "y", "height");
  return rows.flatMap((row) => {
    const right = middle - middleOf(row, "x", "width");
    const stacks = partsOf(row, "x", "width");
    return stacks.flatMap((stack) => {
      const down = middleOf(row, "y", "height") - middleOf(stack, "y", "height");
      const inside = rows.length + stacks.length > 2 ? balance(stack, middleOf(stack, "x", "width")) : stack;
      return inside.map(([id, place]): Entry => [id, { ...place, x: place.x + right, y: place.y + down }]);
    });
  });
}

/** The length of some cells with the gaps between them. */
export const lengthOf = (cells: number, cell: number) => cells * (cell + GAP) - GAP;
