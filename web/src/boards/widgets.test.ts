import { describe, expect, it } from "vitest";
import { keyOf } from "../things/store";
import type { AppLink, Shown, Thing, Widget } from "../types";
import {
  automatic,
  doablesOf,
  HOME,
  move,
  obstacleOf,
  groupsOf,
  offersOf,
  pathOf,
  stepFor,
  titleOf,
  withHome,
  wordsOfStep,
} from "./widgets";

const shown = (id: string, change: Partial<Thing> = {}, level: Shown["level"] = "control"): Shown => ({
  plugin: "p",
  level,
  thing: { id, title: id, ...change },
});
const home = (...all: Shown[]) => new Map(all.map((one) => [keyOf(one.plugin, one.thing.id), one]));

const ROOM = { type: "string", oneOf: [{ const: "7", title: "Kitchen" }, { const: "9", title: "Hall" }] };
const robot = shown("robot", {
  actions: {
    "clean-room": { title: "Clean a room", input: { type: "object", properties: { room: ROOM } } },
    stop: { title: "Stop", ready: false },
  },
  widgets: { map: { title: "Map", view: "/?robot=1&widget=map", sizes: ["large", "small"] } },
});
const lamp = shown("lamp", {
  area: "Study",
  properties: { on: { type: "boolean", means: "on-off", writable: true }, key: { type: "string", secret: true } },
  values: { on: false },
});

describe("a button", () => {
  it("is filled in and says what it does", () => {
    const all = home(robot, lamp);
    const clean = stepFor(robot, doablesOf(robot)[0]);
    expect(clean.input).toEqual({ room: "7" });
    expect(wordsOfStep(clean, all)).toBe("Clean a room: Kitchen");
    expect(obstacleOf([clean], all)).toBeUndefined();
    const off = { plugin: "p", thing: "lamp", property: "on", input: false };
    expect(wordsOfStep(off, all)).toBe("Turn off");
    const widget: Widget = { id: "a", kind: "button", size: "mini", config: { steps: [off, clean] } };
    expect(titleOf(widget, all)).toBe("Turn off and 1 more");
    expect(titleOf({ ...widget, config: { ...widget.config, title: "Good night" } }, all)).toBe("Good night");
  });

  it("waits when one of its actions cannot be done", () => {
    const all = home(robot);
    expect(obstacleOf([], all)).toBe("No action");
    expect(obstacleOf([{ plugin: "p", thing: "robot", action: "stop" }], all)).toBe("Unavailable");
    expect(obstacleOf([{ plugin: "p", thing: "gone", action: "stop" }], all)).toBe("Offline");
  });

  it("offers nothing to somebody who may only look", () => {
    expect(doablesOf(shown("lamp", lamp.thing, "view"))).toEqual([]);
  });
});

describe("a board", () => {
  it("shows everything by area until a person makes one", () => {
    const second = shown("second", { area: "Study" });
    const other = shown("other");
    const kinds = automatic([robot, lamp, second, other]).map(({ kind, thing, config }) => thing?.thing ?? `${kind} ${config.title}`);
    expect(kinds).toEqual(["robot", "other", "heading Study", "lamp", "second"]);
    expect(automatic([robot, lamp])).toHaveLength(2);
  });

  it("always starts with the home", () => {
    const other = { id: "b", name: "Upstairs", widgets: [] };
    expect(withHome([other]).map(({ id }) => id)).toEqual([HOME, "b"]);
    const own = { id: HOME, name: "Ours", widgets: [] };
    expect(withHome([other, own])).toEqual([own, other]);
  });

  it("makes room where a widget is put", () => {
    const widgets = ["a", "b", "c"].map((id): Widget => ({ id, kind: "card", size: "small", config: {} }));
    const order = (id: string, to: number) => move(widgets, id, to).map((one) => one.id).join("");
    expect(order("a", 2)).toBe("bca");
    expect(order("c", 0)).toBe("cab");
    expect(order("a", 3)).toBe("abc");
    expect(order("x", 0)).toBe("abc");
  });

  it("offers the widgets of plugins, and the ones that fit what there is", () => {
    expect(offersOf(home(robot, lamp)).map(({ title }) => title)).toEqual(["Map", "Component", "Button", "Value", "Group"]);
    expect(offersOf(home()).map(({ title }) => title)).toEqual(["Group"]);
  });

  it("says which plugin a widget is from, as two can call theirs the same", () => {
    const cloud: Shown = { plugin: "weather", level: "view", thing: { ...robot.thing, id: "cloud" } };
    const apps = [{ id: "weather", name: "Open Weather" }] as AppLink[];
    const groups = groupsOf(offersOf(home(robot, cloud, lamp)), apps).map(([name, offers]) => [name, offers.map(({ title }) => title)]);
    expect(groups).toEqual([
      [robot.plugin, ["Map"]],
      ["Open Weather", ["Map"]],
      ["Open Home", ["Component", "Button", "Value", "Group"]],
    ]);
  });

  it("offers a widget once, however many things have it", () => {
    const other = shown("other", { widgets: robot.thing.widgets });
    const foreign = { ...other, plugin: "q" };
    const maps = offersOf(home(robot, other, foreign)).filter(({ title }) => title === "Map");
    expect(maps.map((offer) => offer.make().thing)).toEqual([
      { plugin: "p", thing: "robot" },
      { plugin: "q", thing: "other" },
    ]);
  });

  it("tells a page of a plugin what was chosen", () => {
    const url = new URL(pathOf("/?robot=1&widget=map", { look: "plan" }, "wide"), "http://x/");
    expect(Object.fromEntries(url.searchParams)).toEqual({
      robot: "1",
      widget: "map",
      config: '{"look":"plan"}',
      size: "wide",
    });
  });
});
