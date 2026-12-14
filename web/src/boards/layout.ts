import type { Widget, WidgetSize } from "../types";

export const GAP = 12;
export const CELL = 80;
const FEWEST = 4;
const MOST = 12;
const LARGEST_CELL = 120;
const SMALLEST_CELL = 63;
const FEWEST_FREE = 6;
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

/** A grid to put widgets on by hand. Its cells grow to fill the board. */
export type FreeGrid = { columns: number; cell: number };

/** The most columns that a person can choose on a board this wide, or none on a phone. */
export function mostColumns(width: number): number {
  const fit = Math.floor((width + GAP) / (SMALLEST_CELL + GAP));
  return fit < FEWEST_FREE ? 0 : Math.min(MOST, fit);
}

export const fewestColumns = FEWEST_FREE;

/** The grid with this many columns, unless the board is too narrow for it. */
export function freeGridOf(width: number, columns: number): FreeGrid | undefined {
  const cell = Math.min(LARGEST_CELL, (width - (columns - 1) * GAP) / columns);
  return cell < SMALLEST_CELL ? undefined : { columns, cell };
}

/**
 * Finds a place for every widget. With `isFree` each lies where it was put, and otherwise they go in order, each to the first gap that takes it. A heading
 * begins a part of its own. Within a part every row is in the middle of the board, and what is lower
 * than its neighbours is in the middle of the row. While the board is edited an empty part has a row
 * to put something in.
 */
export function placesOf(widgets: Widget[], columns: number, isEditing = false, isFree = false): Places {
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
    const packed = isFree ? settle(part, columns) : pack(part, columns);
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

const HALF = 2;

const meet = (one: Place, two: Place) =>
  one.x < two.x + two.width && two.x < one.x + one.width && one.y < two.y + two.height && two.y < one.y + one.height;

/**
 * Leaves every widget of a part where it was put. The first ones keep their place, and what would lie
 * over them goes down. One that was never put anywhere takes the first gap.
 */
export function settle(widgets: Widget[], columns: number): { places: Map<string, Place>; height: number } {
  const places = new Map<string, Place>();
  const blockOf = (place: Place) => [...places.values()].find((other) => meet(place, other));
  const sizeOf = ({ size }: Widget) => ({ width: Math.min(SPANS[size][0], columns), height: SPANS[size][1] });
  for (const widget of widgets.filter(({ at }) => at)) {
    const { width, height } = sizeOf(widget);
    const { x, y } = widget.at ?? { x: 0, y: 0 };
    const place = { x: Math.min(x / HALF, columns - width), y: y / HALF, width, height };
    for (let block = blockOf(place); block; block = blockOf(place)) {
      place.y = block.y + block.height;
    }
    places.set(widget.id, place);
  }
  for (const widget of widgets.filter(({ at }) => !at)) {
    const place = { x: 0, y: 0, ...sizeOf(widget) };
    while (blockOf(place)) {
      const isEnd = place.x + place.width >= columns;
      place.x = isEnd ? 0 : place.x + 1;
      place.y += isEnd ? 1 : 0;
    }
    places.set(widget.id, place);
  }
  return { places, height: Math.max(0, ...[...places.values()].map(({ y, height }) => y + height)) };
}

/** Writes the places of a part into its widgets, to be kept. */
export const pin = (widgets: Widget[], places: Map<string, Place>, top = 0): Widget[] =>
  widgets.map((widget) => {
    const place = places.get(widget.id);
    return place && widget.kind !== "heading"
      ? { ...widget, at: { x: Math.round(place.x * HALF), y: Math.round((place.y - top) * HALF) } }
      : widget;
  });

/** Where the widgets of a part begin, under the heading if there is one. */
export const bodyOf = (tops: number[], part: number) => tops[part] + (part > 0 ? HEADING_ROWS : 0);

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
