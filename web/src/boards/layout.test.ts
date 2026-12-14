import { describe, expect, it } from "vitest";
import type { Widget, WidgetSize } from "../types";
import { chosenGridOf, GAP, gridOf, lengthOf, mostColumns, placesOf } from "./layout";

const widget = (id: string, size: WidgetSize, kind = "card"): Widget => ({ id, kind, size, config: {} });
const at = (widgets: Widget[], columns: number) =>
  Object.fromEntries([...placesOf(widgets, columns).places].map(([id, { x, y }]) => [id, [x, y]]));

describe("the places on a board", () => {
  it("fill the gaps in order", () => {
    const widgets = [widget("a", "small"), widget("b", "mini"), widget("c", "mini"), widget("d", "wide")];
    expect(at(widgets, 4)).toEqual({ a: [0, 0], b: [2, 0], c: [2, 1], d: [0, 2] });
  });

  it("begin at the left and at the top, whatever the width", () => {
    expect(at([widget("a", "small")], 4)).toEqual({ a: [0, 0] });
    expect(at([widget("a", "small"), widget("b", "small"), widget("c", "mini")], 20)).toEqual({ a: [0, 0], b: [2, 0], c: [4, 0] });
  });

  it("stay under their heading", () => {
    const widgets = [widget("a", "small"), widget("h", "wide", "heading"), widget("b", "mini")];
    expect(at(widgets, 4)).toEqual({ a: [0, 0], h: [0, 2], b: [0, 2.5] });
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
    expect([296, 336, 366, 416].map((width) => gridOf(width).columns)).toEqual([4, 4, 4, 4]);
  });

  it("fill the whole width of every screen, in an even number of columns", () => {
    for (const width of [296, 366, 416, 600, 820, 1092, 1836, 2500, 3800]) {
      const { columns, cell } = gridOf(width);
      expect(lengthOf(columns, cell)).toBeCloseTo(width);
      expect(columns % 2).toBe(0);
    }
  });
});

describe("a board arranged by hand", () => {
  const put = (id: string, x: number, y: number, size: WidgetSize = "small"): Widget => ({ ...widget(id, size), at: { x, y } });
  const free = (widgets: Widget[], columns = 12) =>
    Object.fromEntries([...placesOf(widgets, columns, false, true).places].map(([id, { x, y }]) => [id, [x, y]]));

  it("fills the width with the columns that were chosen", () => {
    expect(chosenGridOf(1836, 12)?.cell).toBe((1836 - 11 * GAP) / 12);
    expect(chosenGridOf(700, 12)).toBeUndefined();
    expect(chosenGridOf(366, 6)).toBeUndefined();
  });

  it("offers no columns on a phone", () => {
    expect(mostColumns(366)).toBe(0);
    expect(mostColumns(812)).toBe(10);
    expect(mostColumns(1836)).toBe(24);
  });

  it("leaves no gap above a widget", () => {
    expect(free([put("a", 0, 6), put("b", 8, 2), put("c", 8, 14)])).toEqual({ a: [0, 0], b: [4, 0], c: [4, 2] });
  });

  it("takes places of half a cell from before to whole ones", () => {
    expect(free([put("a", 3, 7), put("b", 9, 0)])).toEqual({ a: [2, 0], b: [5, 0] });
  });

  it("finds a gap for a widget that was never put anywhere", () => {
    expect(free([put("a", 0, 0), widget("n", "small")])).toEqual({ a: [0, 0], n: [2, 0] });
  });
});
