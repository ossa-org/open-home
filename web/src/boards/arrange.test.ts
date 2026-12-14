import { describe, expect, it } from "vitest";
import type { Widget, WidgetSize } from "../types";
import { addTo, aim, aimFree, groupsOf, nudge, pinAll, resizeFree, sizeAfter, sizeNear } from "./arrange";

const widget = (id: string, size: WidgetSize = "small", kind = "card"): Widget => ({ id, kind, size, config: {} });
const group = (id: string) => widget(id, "wide", "heading");
const order = (widgets: Widget[]) => widgets.map(({ id }) => id).join("");

const board = [widget("a"), widget("b"), group("G"), widget("c"), widget("d"), group("H"), widget("e")];
const held = (id: string, x: number, y: number, widgets = board) => order(aim(widgets, id, { x, y }, 4).widgets);

describe("a widget that is held", () => {
  it("takes the place of the one under it", () => {
    expect(held("a", 3, 1)).toBe("baGcdHe");
    expect(held("e", 1, 3)).toBe("abGecdH");
  });

  it("goes into a group by its name", () => {
    expect(held("a", 2, 2.2)).toBe("bGacdHe");
  });

  it("goes to the end of a group beside its last widget", () => {
    expect(held("a", 0.5, 5.5)).toBe("bGcdHea");
  });

  it("goes into an empty group", () => {
    const widgets = [widget("a"), group("G"), group("H"), widget("b")];
    expect(held("b", 2, 3, widgets)).toBe("aGbH");
  });

  it("leaves every group above the board", () => {
    expect(held("d", 2, -0.5)).toBe("dabGcHe");
  });

  it("goes to the end below the board", () => {
    expect(held("a", 2, 20)).toBe("bGcdHea");
  });

  it("stays where it is over itself", () => {
    expect(held("a", 1, 1)).toBe("abGcdHe");
  });
});

describe("a group that is held", () => {
  it("takes along what is in it", () => {
    expect(held("G", 2, 6.5)).toBe("abHeGcd");
    expect(held("H", 2, 2.1)).toBe("abHeGcd");
  });

  it("waits for the middle of the next one", () => {
    expect(held("G", 2, 4.6)).toBe("abGcdHe");
  });

  it("never goes before the widgets without a group", () => {
    expect(held("H", 2, -3)).toBe("abHeGcd");
  });
});

describe("the groups", () => {
  it("begin with what has none", () => {
    expect(groupsOf(board).map(order)).toEqual(["ab", "Gcd", "He"]);
  });
});

describe("a new widget", () => {
  it("goes to the end of its group", () => {
    expect(order(addTo(board, widget("n"), "G"))).toBe("abGcdnHe");
    expect(order(addTo(board, widget("n")))).toBe("abGcdHen");
  });

  it("is never a group inside a group", () => {
    expect(order(addTo(board, group("N"), "G"))).toBe("abGcdHeN");
  });
});

describe("the size", () => {
  const sizes: WidgetSize[] = ["small", "mini", "wide", "large"];

  it("is the closest one", () => {
    expect(sizeNear(sizes, 2.2, 1.2)).toBe("mini");
    expect(sizeNear(sizes, 3.6, 2.3)).toBe("wide");
    expect(sizeNear(sizes, 4.4, 3.8)).toBe("large");
    expect(sizeNear(["small"], 4, 4)).toBe("small");
  });

  it("goes round", () => {
    expect(sizeAfter(sizes, "mini")).toBe("small");
    expect(sizeAfter(sizes, "large")).toBe("mini");
  });
});

describe("a board arranged by hand", () => {
  const put = (id: string, x: number, y: number, size: WidgetSize = "small"): Widget => ({ ...widget(id, size), at: { x, y } });
  const spots = (widgets: Widget[]) => Object.fromEntries(widgets.map(({ id, at }) => [id, at && [at.x, at.y]]));
  const drop = (widgets: Widget[], id: string, x: number, y: number) => aimFree(widgets, id, { x, y }, { x, y }, 12).widgets;

  it("begins with the places the widgets have", () => {
    expect(spots(pinAll([widget("a"), widget("b"), group("G"), widget("c")], 12, false))).toEqual({
      a: [0, 0],
      b: [4, 0],
      G: undefined,
      c: [0, 0],
    });
  });

  it("keeps a widget in the column where it is dropped, and takes it up", () => {
    expect(spots(drop([put("a", 8, 0), put("b", 12, 0)], "a", 1.6, 3.4))).toEqual({ a: [4, 0], b: [12, 0] });
  });

  it("keeps it inside the board", () => {
    expect(spots(drop([put("a", 8, 0)], "a", 30, -4))).toEqual({ a: [20, 0] });
  });

  it("moves what lies under it down, and nothing else", () => {
    const widgets = [put("a", 0, 0), put("b", 8, 0), put("c", 8, 4), put("d", 16, 0)];
    expect(spots(drop(widgets, "a", 4, 0))).toEqual({ a: [8, 0], b: [8, 4], c: [8, 8], d: [16, 0] });
  });

  it("changes places with the one below once it is half way past", () => {
    const widgets = [put("a", 0, 0), put("b", 0, 4)];
    expect(spots(drop(widgets, "a", 0, 0.9))).toEqual({ a: [0, 0], b: [0, 4] });
    expect(spots(drop(widgets, "a", 0, 1.2))).toEqual({ b: [0, 0], a: [0, 4] });
  });

  it("moves a widget to the group it is dropped on", () => {
    const next = drop([put("a", 0, 0), put("b", 8, 0), group("G"), put("c", 0, 0)], "a", 6, 2.5);
    expect(order(next)).toBe("bGca");
    expect(spots(next).a).toEqual([12, 0]);
  });

  it("is read from the top and the left on a phone", () => {
    expect(order(drop([put("a", 0, 0), put("b", 8, 0)], "a", 8, 0))).toBe("ba");
  });

  it("moves with the keys, and stops at the edge", () => {
    const widgets = [put("a", 0, 0), put("b", 0, 4)];
    expect(spots(nudge(widgets, "a", 1, 0, 12)).a).toEqual([2, 0]);
    expect(spots(nudge(widgets, "a", -1, 0, 12)).a).toEqual([0, 0]);
    expect(spots(nudge(widgets, "a", 0, 1, 12))).toEqual({ b: [0, 0], a: [0, 4] });
    expect(spots(nudge(widgets, "b", 0, -1, 12))).toEqual({ b: [0, 0], a: [0, 4] });
  });

  it("makes room for one that grows", () => {
    expect(spots(resizeFree([put("a", 0, 0), put("b", 4, 0)], "a", "wide", 12))).toEqual({ a: [0, 0], b: [4, 4] });
  });

  it("fits a grid with fewer columns", () => {
    expect(spots(pinAll([put("a", 0, 0), put("b", 20, 0)], 6, true))).toEqual({ a: [0, 0], b: [8, 0] });
  });
});
