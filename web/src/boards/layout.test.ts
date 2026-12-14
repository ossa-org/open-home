import { describe, expect, it } from "vitest";
import type { Widget, WidgetSize } from "../types";
import { freeGridOf, gridOf, mostColumns, placesOf } from "./layout";

const widget = (id: string, size: WidgetSize, kind = "card"): Widget => ({ id, kind, size, config: {} });
const at = (widgets: Widget[], columns: number) =>
  Object.fromEntries([...placesOf(widgets, columns).places].map(([id, { x, y }]) => [id, [x, y]]));

describe("the places on a board", () => {
  it("fill the gaps in order", () => {
    const widgets = [widget("a", "small"), widget("b", "mini"), widget("c", "mini"), widget("d", "wide")];
    expect(at(widgets, 4)).toEqual({ a: [0, 0], b: [2, 0], c: [2, 1], d: [0, 2] });
  });

  it("are in the middle of the board", () => {
    expect(at([widget("a", "small")], 11)).toEqual({ a: [4.5, 0] });
    expect(at([widget("a", "small"), widget("b", "small")], 12)).toEqual({ a: [4, 0], b: [6, 0] });
  });

  it("leave the same room on both sides of every row", () => {
    const widgets = [widget("a", "small"), widget("b", "small"), widget("c", "mini")];
    expect(at(widgets, 4)).toEqual({ a: [0, 0], b: [2, 0], c: [1, 2] });
  });

  it("put a low one in the middle beside a high one", () => {
    expect(at([widget("a", "large"), widget("b", "mini")], 6)).toEqual({ a: [0, 0], b: [4, 1.5] });
    expect(at([widget("a", "large"), widget("b", "mini"), widget("c", "mini")], 6)).toEqual({
      a: [0, 0],
      b: [4, 1],
      c: [4, 2],
    });
  });

  it("are balanced inside a stack as well", () => {
    const widgets = [widget("a", "wide"), widget("b", "large"), widget("c", "small"), widget("d", "mini")];
    expect(at(widgets, 8)).toEqual({ a: [0, 0], b: [4, 0], c: [0, 2], d: [2, 2.5] });
  });

  it("stay under their heading", () => {
    const widgets = [widget("a", "small"), widget("h", "wide", "heading"), widget("b", "mini")];
    expect(at(widgets, 4)).toEqual({ a: [1, 0], h: [0, 2], b: [1, 2.5] });
    expect(placesOf(widgets, 4).rows).toBe(3.5);
  });

  it("never lie over each other", () => {
    const sizes: WidgetSize[] = ["large", "mini", "small", "wide", "mini", "large", "small", "mini"];
    for (const columns of [4, 5, 7, 12]) {
      const { places } = placesOf(sizes.map((size, id) => widget(String(id), size)), columns);
      const all = [...places.values()];
      const meet = all.some((one, at) =>
        all.slice(at + 1).some(
          (two) =>
            one.x < two.x + two.width && two.x < one.x + one.width && one.y < two.y + two.height && two.y < one.y + one.height,
        ),
      );
      expect(meet).toBe(false);
      expect(all.every(({ x, width }) => x >= 0 && x + width <= columns)).toBe(true);
    }
  });

  it("are four across on a phone", () => {
    expect(gridOf(358)).toEqual({ columns: 4, cell: 80 });
    expect(gridOf(288)).toEqual({ columns: 4, cell: 63 });
    expect(gridOf(2000)).toEqual({ columns: 12, cell: 80 });
  });
});

describe("a grid to put widgets on", () => {
  it("grows its cells to fill the board, and gives way where they would be too small", () => {
    expect(freeGridOf(1092, 12)).toEqual({ columns: 12, cell: 80 });
    expect(freeGridOf(1092, 6)?.cell).toBe(120);
    expect(freeGridOf(358, 12)).toBeUndefined();
  });

  it("is not there on a phone", () => {
    expect(mostColumns(358)).toBe(0);
    expect(mostColumns(812)).toBe(10);
    expect(mostColumns(2000)).toBe(12);
  });

  it("finds a gap for a widget that was never put anywhere", () => {
    const widgets = [{ ...widget("a", "small"), at: { x: 0, y: 0 } }, widget("n", "small")];
    expect(placesOf(widgets, 12, false, true).places.get("n")).toMatchObject({ x: 2, y: 0 });
  });
});
