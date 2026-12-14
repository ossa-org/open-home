import type { Widget, WidgetSize } from "../types";

export const GAP = 12;
const CELL = 80;
const FEWEST = 4;
const FEWEST_BY_HAND = 6;
const MOST = 24;
const SMALLEST_TO_CHOOSE = 63;
const SMALLEST_TO_SHOW = 48;
const LARGEST_AS_IT_IS = 96;
const HEADING_ROWS = 0.5;
const HALVES = 2;

/** Width and height of each size, in cells. */
export const SPANS: Record<WidgetSize, [number, number]> = { mini: [2, 1], small: [2, 2], wide: [4, 2], large: [4, 4] };

/** A place on the board in cells. */
export type Place = { x: number; y: number; width: number; height: number };

/** The place of every widget, where each part begins, and the parts with nothing in them. */
export type Places = { places: Map<string, Place>; empty: Place[]; tops: number[]; rows: number };

/** The columns of a board and how wide each is. Together with the gaps they fill the board. */
export type Grid = { columns: number; cell: number };

const gridWith = (width: number, columns: number): Grid => ({ columns, cell: (width - (columns - 1) * GAP) / columns });

/** An even number of columns, because every widget is an even number of them wide. */
const columnsFor = (width: number, cell: number) => Math.min(MOST, Math.floor((width + GAP) / (cell + GAP) / 2) * 2);

/** The grid of a board that nobody has arranged. A phone always has four columns. */
export const gridOf = (width: number): Grid => gridWith(width, Math.max(FEWEST, columnsFor(width, CELL)));

/** The most columns that a person can choose on a board this wide, or none on a phone. */
export function mostColumns(width: number): number {
  const most = columnsFor(width, SMALLEST_TO_CHOOSE);
  return most < FEWEST_BY_HAND ? 0 : most;
}

export const fewestColumns = FEWEST_BY_HAND;

/** The grid with the columns a person chose, unless the board is too narrow for it. */
export function chosenGridOf(width: number, columns: number): Grid | undefined {
  const grid = gridWith(width, columns);
  return mostColumns(width) === 0 || grid.cell < SMALLEST_TO_SHOW ? undefined : grid;
}

/** How much larger or smaller the inside of a widget is drawn, so that it suits its cells. */
export const scaleOf = (cell: number) => Math.max(1, cell / LARGEST_AS_IT_IS) * Math.min(1, cell / SMALLEST_TO_CHOOSE);

/**
 * Finds a place for every widget. With `isFree` each stays in the columns it was put in and moves up
 * as far as it can, and otherwise they go in order, each to the first gap that takes it. So the gaps
 * between them are all the same. A heading begins a part of its own. While the board is edited an
 * empty part has a row to put something in.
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

const meet = (one: Place, two: Place) =>
  one.x < two.x + two.width && two.x < one.x + one.width && one.y < two.y + two.height && two.y < one.y + one.height;

const sizeIn = ({ size }: Widget, columns: number) => ({ width: Math.min(SPANS[size][0], columns), height: SPANS[size][1] });

const heightOf = (places: Map<string, Place>) => Math.max(0, ...[...places.values()].map(({ y, height }) => y + height));

/** Puts a widget into the first gap that takes it. */
function fill(places: Map<string, Place>, widget: Widget, columns: number) {
  const place = { x: 0, y: 0, ...sizeIn(widget, columns) };
  while ([...places.values()].some((other) => meet(place, other))) {
    const isEnd = place.x + place.width >= columns;
    place.x = isEnd ? 0 : place.x + 1;
    place.y += isEnd ? 1 : 0;
  }
  places.set(widget.id, place);
}

function pack(widgets: Widget[], columns: number) {
  const places = new Map<string, Place>();
  widgets.forEach((widget) => fill(places, widget, columns));
  return { places, height: heightOf(places) };
}

/**
 * Leaves every widget of a part in its columns. The first ones keep their place and what would lie over
 * them goes down, then all move up as far as they can. One that was never put anywhere takes the
 * first gap.
 */
export function settle(widgets: Widget[], columns: number): { places: Map<string, Place>; height: number } {
  const pushed: [string, Place][] = [];
  for (const widget of widgets) {
    if (widget.at) {
      const size = sizeIn(widget, columns);
      const x = Math.min(Math.round(widget.at.x / HALVES), columns - size.width);
      const place = { x, y: Math.round(widget.at.y / HALVES), ...size };
      const block = () => pushed.find(([, other]) => meet(place, other))?.[1];
      for (let under = block(); under; under = block()) {
        place.y = under.y + under.height;
      }
      pushed.push([widget.id, place]);
    }
  }
  const places = new Map<string, Place>();
  for (const [id, place] of pushed.toSorted(([, left], [, right]) => left.y - right.y)) {
    const isFree = (y: number) => ![...places.values()].some((other) => meet({ ...place, y }, other));
    while (place.y > 0 && isFree(place.y - 1)) {
      place.y -= 1;
    }
    places.set(id, place);
  }
  widgets.filter(({ at }) => !at).forEach((widget) => fill(places, widget, columns));
  return { places, height: heightOf(places) };
}

/** Writes the places of a part into its widgets, to be kept. */
export const pin = (widgets: Widget[], places: Map<string, Place>, top = 0): Widget[] =>
  widgets.map((widget) => {
    const place = places.get(widget.id);
    return place && widget.kind !== "heading"
      ? { ...widget, at: { x: place.x * HALVES, y: (place.y - top) * HALVES } }
      : widget;
  });

/** Where the widgets of a part begin, under the heading if there is one. */
export const bodyOf = (tops: number[], part: number) => tops[part] + (part > 0 ? HEADING_ROWS : 0);

/** The length of some cells with the gaps between them. */
export const lengthOf = (cells: number, cell: number) => cells * (cell + GAP) - GAP;
