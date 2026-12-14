import type { Widget, WidgetSize } from "../types";
import { placesOf, SPANS, type Place } from "./layout";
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
  return isGroup(held) ? aimGroup(widgets, id, spot, columns) : aimWidget(widgets, held, spot, columns);
}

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

function aimGroup(widgets: Widget[], id: string, spot: Spot, columns: number): Aim {
  const { rows, tops } = placesOf(widgets, columns, true);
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
