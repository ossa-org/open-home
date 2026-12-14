import type { Widget, WidgetSize } from "../types";
import { bodyOf, pin, placesOf, settle, SPANS, type Place } from "./layout";
import { move } from "./widgets";

/** A spot on the board, in cells. */
export type Spot = { x: number; y: number };

/** What a widget is held over, and the order the board gets from it. */
export type Aim = { over: string; widgets: Widget[] };

const isGroup = (widget: Widget) => widget.kind === "heading";

/** The widgets before the first group, then every group with what is in it. */
export function groupsOf(widgets: Widget[]): Widget[][] {
  const groups: Widget[][] = [[]];
  for (const widget of widgets) {
    if (isGroup(widget)) {
      groups.push([]);
    }
    groups.at(-1)?.push(widget);
  }
  return groups;
}

/** The board with a widget at the end of a group, or at its own end without one. */
export const addTo = (widgets: Widget[], added: Widget, group?: string): Widget[] => {
  const groups = groupsOf(widgets);
  const at = groups.findIndex(([first]) => first?.id === group);
  return at < 0 || isGroup(added) ? [...widgets, added] : groups.with(at, [...groups[at], added]).flat();
};

const holds = (place: Place | undefined, { x, y }: Spot) =>
  place !== undefined && x >= place.x && x < place.x + place.width && y >= place.y && y < place.y + place.height;

/** The order of the board when a widget is held at a spot. A group takes along what is in it. */
export function aim(widgets: Widget[], id: string, spot: Spot, columns: number): Aim {
  const held = widgets.find((widget) => widget.id === id);
  if (!held) {
    return { over: "", widgets };
  }
  if (isGroup(held)) {
    const { tops, rows } = placesOf(widgets, columns, true);
    return aimGroup(widgets, id, spot, tops, rows);
  }
  return aimWidget(widgets, held, spot, columns);
}

const isAbove = (left: Widget, right: Widget) =>
  (left.at?.y ?? 0) - (right.at?.y ?? 0) || (left.at?.x ?? 0) - (right.at?.x ?? 0);

/** A part with one widget that stays where it is put, while the others make room below it. */
function settleAround(part: Widget[], id: string, columns: number): Widget[] {
  const inOrder = part.filter(({ kind }) => kind !== "heading").toSorted(isAbove);
  const first = inOrder.filter((widget) => widget.id === id);
  const { places } = settle([...first, ...inOrder.filter((widget) => widget.id !== id)], columns);
  return [...part.filter(isGroup), ...pin(inOrder, places).toSorted(isAbove)];
}

/** The widgets with the places they have now, so that they can be moved one by one. */
export function pinAll(widgets: Widget[], columns: number, isFree: boolean): Widget[] {
  const { places, tops } = placesOf(widgets, columns, false, isFree);
  return groupsOf(widgets).flatMap((part, at) => settleAround(pin(part, places, bodyOf(tops, at)), "", columns));
}

/**
 * The board when a widget is held with its corner at a spot, on a grid that keeps it there. The group
 * is the one under `hand`. A group that is held moves as on every board.
 */
export function aimFree(widgets: Widget[], id: string, hand: Spot, corner: Spot, columns: number): Aim {
  const held = widgets.find((widget) => widget.id === id);
  const { tops, rows } = placesOf(widgets, columns, true, true);
  if (!held || isGroup(held)) {
    return held ? aimGroup(widgets, id, hand, tops, rows) : { over: "", widgets };
  }
  const part = Math.max(0, tops.findLastIndex((top) => top <= hand.y));
  const width = Math.min(SPANS[held.size][0], columns);
  const at = {
    x: Math.round(Math.min(Math.max(0, corner.x), columns - width) * 2),
    y: Math.round(Math.max(0, corner.y - bodyOf(tops, part)) * 2),
  };
  const groups = groupsOf(widgets.filter((widget) => widget !== held));
  const next = groups.with(part, settleAround([...groups[part], { ...held, at }], id, columns));
  return { over: `${part} ${at.x} ${at.y}`, widgets: next.flat() };
}

/** Moves a widget by half a cell, for the arrow keys. */
export function nudge(widgets: Widget[], id: string, right: number, down: number, columns: number): Widget[] {
  return groupsOf(widgets).flatMap((part) => {
    const held = part.find((widget) => widget.id === id);
    if (!held?.at) {
      return part;
    }
    const most = (columns - Math.min(SPANS[held.size][0], columns)) * 2;
    const at = { x: Math.min(most, Math.max(0, held.at.x + right)), y: Math.max(0, held.at.y + down) };
    return settleAround(part.map((widget) => (widget === held ? { ...held, at } : widget)), id, columns);
  });
}

/** Gives a widget another size where it lies, and the others make room. */
export const resizeFree = (widgets: Widget[], id: string, size: WidgetSize, columns: number): Widget[] =>
  groupsOf(widgets).flatMap((part) =>
    part.some((widget) => widget.id === id)
      ? settleAround(part.map((widget) => (widget.id === id ? { ...widget, size } : widget)), id, columns)
      : part,
  );

function aimWidget(widgets: Widget[], held: Widget, spot: Spot, columns: number): Aim {
  const { places, rows, tops } = placesOf(widgets, columns, true);
  const rest = widgets.filter((widget) => widget !== held);
  if (spot.y < 0) {
    return { over: "start", widgets: [held, ...rest] };
  }
  if (spot.y >= rows) {
    return { over: "end", widgets: [...rest, held] };
  }
  const under = widgets.find((widget) => widget !== held && holds(places.get(widget.id), spot));
  if (under && !isGroup(under)) {
    return { over: under.id, widgets: move(widgets, held.id, widgets.indexOf(under)) };
  }
  const groups = groupsOf(widgets);
  const at = tops.findLastIndex((top) => top <= spot.y);
  if (groups[at]?.includes(held)) {
    return { over: held.id, widgets };
  }
  const next = groupsOf(rest);
  next[at] = under ? [under, held, ...next[at].slice(1)] : [...next[at], held];
  return { over: `group ${at}`, widgets: next.flat() };
}

function aimGroup(widgets: Widget[], id: string, spot: Spot, tops: number[], rows: number): Aim {
  const groups = groupsOf(widgets);
  const from = groups.findIndex(([first]) => first?.id === id);
  const at = Math.max(1, tops.findLastIndex((top) => top <= Math.max(0, spot.y)));
  const middle = (tops[at] + (tops[at + 1] ?? rows)) / 2;
  const isPast = at > from ? spot.y >= middle : spot.y < middle;
  if (at === from || !isPast) {
    return { over: id, widgets };
  }
  const rest = groups.filter((_, place) => place !== from);
  return { over: `group ${at} ${from}`, widgets: [...rest.slice(0, at), groups[from], ...rest.slice(at)].flat() };
}

/** The size that comes closest to a width and a height in cells. */
export function sizeNear(sizes: WidgetSize[], width: number, height: number): WidgetSize | undefined {
  const far = (size: WidgetSize) => Math.hypot(SPANS[size][0] - width, SPANS[size][1] - height);
  return sizes.toSorted((left, right) => far(left) - far(right))[0];
}

const ROOM: WidgetSize[] = ["mini", "small", "wide", "large"];

/** The next larger size, and the smallest after the largest. */
export function sizeAfter(sizes: WidgetSize[], size: WidgetSize): WidgetSize {
  const all = ROOM.filter((one) => sizes.includes(one));
  return all[(all.indexOf(size) + 1) % all.length] ?? size;
}
