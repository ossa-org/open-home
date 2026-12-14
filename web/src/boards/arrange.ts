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

/** A part where the widgets in `first` have their place before the others. */
function settlePart(part: Widget[], columns: number, first: string[] = []): Widget[] {
  const rankOf = ({ id }: Widget) => (first.indexOf(id) + 1 || first.length + 1);
  const ranked = part.filter((widget) => !isGroup(widget)).toSorted((left, right) => rankOf(left) - rankOf(right) || isAbove(left, right));
  return [...part.filter(isGroup), ...pin(ranked, settle(ranked, columns).places).toSorted(isAbove)];
}

/** The widgets with the places they have now, so that they can be moved one by one. */
export function pinAll(widgets: Widget[], columns: number, isFree: boolean): Widget[] {
  const { places, tops } = placesOf(widgets, columns, false, isFree);
  return groupsOf(widgets).flatMap((part, at) => settlePart(pin(part, places, bodyOf(tops, at)), columns));
}

/**
 * Puts a widget into a part with its corner at a spot. What it has come down past by more than half
 * goes above it, and everything else makes room below.
 */
function drop(part: Widget[], held: Widget, from: Spot | undefined, spot: Spot, columns: number): Widget[] {
  const [wide, height] = SPANS[held.size];
  const width = Math.min(wide, columns);
  const x = Math.round(Math.min(Math.max(0, spot.x), columns - width));
  const y = Math.max(0, spot.y);
  const { places } = settle(part.filter((widget) => !isGroup(widget)), columns);
  const passed = [...places]
    .filter(([id, place]) => id !== held.id && from !== undefined && from.y < place.y)
    .filter(([, place]) => x < place.x + place.width && place.x < x + width && y + height > place.y + place.height / 2)
    .map(([id]) => id);
  const at = { x: x * 2, y: Math.round(y) * 2 };
  return settlePart([...part.filter((widget) => widget.id !== held.id), { ...held, at }], columns, [...passed, held.id]);
}

const fromOf = ({ at }: Widget): Spot | undefined => at && { x: at.x / 2, y: at.y / 2 };

/**
 * The board when a widget is held with its corner at a spot, on a board arranged by hand. The group is
 * the one under `hand`. A group that is held moves as on every board.
 */
export function aimFree(widgets: Widget[], id: string, hand: Spot, corner: Spot, columns: number): Aim {
  const held = widgets.find((widget) => widget.id === id);
  const { tops, rows } = placesOf(widgets, columns, true, true);
  if (!held || isGroup(held)) {
    return held ? aimGroup(widgets, id, hand, tops, rows) : { over: "", widgets };
  }
  const part = Math.max(0, tops.findLastIndex((top) => top <= hand.y));
  const groups = groupsOf(widgets);
  const from = groups[part].includes(held) ? fromOf(held) : undefined;
  const spot = { x: corner.x, y: corner.y - bodyOf(tops, part) };
  const rest = groupsOf(widgets.filter((widget) => widget !== held));
  const next = rest.with(part, drop(groups[part], held, from, spot, columns)).flat();
  return { over: next.map(({ id: one, at }) => `${one} ${at?.x} ${at?.y}`).join(), widgets: next };
}

/** Moves a widget by one column, or past the one above or below it, for the arrow keys. */
export function nudge(widgets: Widget[], id: string, right: number, down: number, columns: number): Widget[] {
  return groupsOf(widgets).flatMap((part) => {
    const held = part.find((widget) => widget.id === id);
    const from = held && fromOf(held);
    if (!held || !from) {
      return part;
    }
    const steps = Array.from({ length: down ? SPANS.large[1] : 1 }, (_, at) => at + 1);
    const tries = steps.map((step) => drop(part, held, from, { x: from.x + right, y: from.y + down * step }, columns));
    const hasMoved = (next: Widget[]) => {
      const at = next.find((widget) => widget.id === id)?.at;
      return at?.x !== held.at?.x || at?.y !== held.at?.y;
    };
    return tries.find(hasMoved) ?? part;
  });
}

/** Gives a widget another size where it lies, and the others make room. */
export const resizeFree = (widgets: Widget[], id: string, size: WidgetSize, columns: number): Widget[] =>
  groupsOf(widgets).flatMap((part) =>
    part.some((widget) => widget.id === id)
      ? settlePart(part.map((widget) => (widget.id === id ? { ...widget, size } : widget)), columns, [id])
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
