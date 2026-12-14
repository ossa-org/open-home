import { describe, expect, it } from "vitest";
import type { Widget, WidgetSize } from "../types";
import { addTo, aim, groupsOf, sizeAfter, sizeNear } from "./arrange";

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
