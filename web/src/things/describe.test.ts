import { describe, expect, it } from "vitest";
import { measureIn } from "../degrees";
import type { Property, Shown, Thing } from "../types";
import {
  actionsOf,
  byArea,
  controlOf,
  labelOf,
  lightOf,
  readingOf,
  shortReadingOf,
  rowsOf,
  statusOf,
  stepOf,
  wordsFor,
} from "./describe";

const thing = (change: Partial<Thing>): Thing => ({ id: "a", title: "A", ...change });
const shown = (change: Partial<Thing>, level: Shown["level"] = "control"): Shown => ({
  plugin: "p",
  level,
  thing: thing(change),
});

describe("a control for a property", () => {
  const draw = (property: Property, level: Shown["level"] = "control") =>
    controlOf({ writable: true, ...property }, level);

  it("comes from the schema alone", () => {
    expect(draw({ type: "boolean" })).toBe("switch");
    expect(draw({ type: "integer", minimum: 0, maximum: 9 })).toBe("slider");
    expect(draw({ type: "number" })).toBe("number");
    expect(draw({ type: "string", enum: ["a", "b"] })).toBe("choice");
    expect(draw({ type: "string" })).toBe("text");
  });

  it("is nicer for a known meaning", () => {
    const range = { type: "number", minimum: 2000, maximum: 6500 };
    expect(draw({ ...range, means: "color-temperature" })).toBe("warmth");
    const parts = { hue: { type: "number" }, saturation: { type: "number" } };
    expect(draw({ type: "object", means: "color", properties: parts })).toBe("color");
    expect(draw({ type: "object", means: "color" })).toBe("value");
  });

  it("is only a value for who may not change it", () => {
    expect(draw({ type: "boolean" }, "view")).toBe("value");
    expect(draw({ type: "boolean", level: "manage" })).toBe("value");
    expect(draw({ type: "boolean", writable: false }, "manage")).toBe("value");
    expect(draw({ type: "a-shape-from-the-future" })).toBe("value");
  });
});

describe("words", () => {
  it("make labels out of names", () => {
    expect(labelOf("cleaningTime")).toBe("Cleaning time");
    expect(labelOf("co2-level")).toBe("Co2 level");
    expect(labelOf("x", "CO₂")).toBe("CO₂");
  });

  it("carry the unit", () => {
    expect(wordsFor(60, { unit: "%" })).toBe("60%");
    expect(wordsFor(21.46, { unit: "°C" })).toBe("21.5°C");
    expect(wordsFor(3, { unit: "W" })).toBe("3 W");
    expect(wordsFor(undefined)).toBe("–");
  });

  it("say a temperature in the degrees of the person", () => {
    measureIn("fahrenheit");
    expect(wordsFor(21.46, { unit: "°C" })).toBe("71°F");
    expect(wordsFor(-17.9, { unit: "°C" })).toBe("0°F");
    const properties: Thing["properties"] = { warm: { type: "number", unit: "°C" } };
    const sensor = { id: "a", title: "A", properties, values: { warm: 21.4 } } as unknown as Thing;
    expect(readingOf(sensor)).toBe("71°F");
    expect(shortReadingOf(sensor)).toBe("71°");
    measureIn("celsius");
    expect(shortReadingOf(sensor)).toBe("21°");
  });
});

describe("a thing", () => {
  const lamp: Partial<Thing> = {
    properties: {
      on: { type: "boolean", means: "on-off" },
      bri: { type: "number", means: "level", unit: "%" },
    },
  };

  it("says how it is", () => {
    expect(statusOf(thing({ ...lamp, values: { on: true, bri: 40 } }))).toEqual({
      text: "40%",
      tone: "ready",
    });
    expect(statusOf(thing({ ...lamp, values: { on: false, bri: 40 } })).text).toBe("Off");
    expect(statusOf(thing({ ...lamp, available: false })).tone).toBe("off");
  });

  it("stays calm about a tone nobody knows", () => {
    const properties: Thing["properties"] = {
      status: { type: "string", means: "status" },
      tone: { type: "string", means: "tone" },
    };
    const says = (tone: string) => statusOf(thing({ properties, values: { status: "Busy", tone } })).tone;
    expect(says("warning")).toBe("warning");
    expect(says("from-the-future")).toBe("ready");
  });

  it("lights up only when it is on", () => {
    expect(lightOf(thing({ ...lamp, values: { on: false } }))).toBeUndefined();
    expect(lightOf(thing({ ...lamp, values: { on: true } }))).toContain("color-mix");
  });

  it("shows what it measures", () => {
    const sensor = { properties: { t: { type: "number", unit: "°C" } }, values: { t: 21 } };
    expect(readingOf(thing(sensor))).toBe("21°C");
  });

  it("shows the temperature before the rest, and short where there is little room", () => {
    const properties = { humidity: { type: "number", unit: "%" }, temperature: { type: "number", unit: "°C" } };
    const weather = thing({ properties, values: { humidity: 91, temperature: 21.4 } });
    expect(readingOf(weather)).toBe("21.4°C");
    expect(shortReadingOf(weather)).toBe("21°");
    expect(shortReadingOf(thing({ properties, values: { humidity: 91 } }))).toBe("91%");
    const speed = { properties: { speed: { type: "number", unit: "Mb/s" } }, values: { speed: 4.2 } };
    expect(readingOf(thing(speed))).toBe("4.2 Mb/s");
    expect(shortReadingOf(thing(speed))).toBeUndefined();
    const share = { type: "number", unit: "%" };
    expect(readingOf(thing({ properties: { disk: share, memory: share }, values: { disk: 26, memory: 38 } }))).toBeUndefined();
  });

  it("offers only what the level allows", () => {
    const actions = { go: { title: "Go" }, wipe: { title: "Wipe", level: "manage" as const } };
    expect(actionsOf(shown({ actions })).map(([name]) => name)).toEqual(["go"]);
    expect(actionsOf(shown({ actions }, "view"))).toEqual([]);
  });

  it("puts the main controls first", () => {
    const properties: Thing["properties"] = {
      effect: { type: "string" },
      bri: { type: "number", means: "level" },
      on: { type: "boolean", means: "on-off" },
      state: { type: "string", means: "status" },
      key: { type: "string", secret: true },
    };
    expect(rowsOf(thing({ properties })).map(([name]) => name)).toEqual(["on", "bri", "effect"]);
  });

  it("leaves out a list and an object that nobody can change", () => {
    const properties: Thing["properties"] = {
      days: { type: "array" },
      spot: { type: "object" },
      color: { type: "object", means: "color", writable: true },
      sky: { type: "string" },
    };
    expect(rowsOf(thing({ properties })).map(([name]) => name)).toEqual(["color", "sky"]);
  });

  it("says a choice by its title", () => {
    const sky = { type: "string", oneOf: [{ const: "fair", title: "Partly cloudy" }, { const: "fog" }] };
    expect(wordsFor("fair", sky)).toBe("Partly cloudy");
    expect(wordsFor("fog", sky)).toBe("Fog");
    expect(wordsFor(1, { type: "integer", oneOf: [{ const: 1, title: "Low" }] })).toBe("Low");
  });
});

it("a step is as fine as the range", () => {
  expect(stepOf({ type: "number", minimum: 0, maximum: 1 })).toBe(0.01);
  expect(stepOf({ type: "number", minimum: 0, maximum: 100 })).toBe(1);
  expect(stepOf({ type: "integer", minimum: 0, maximum: 3 })).toBe(1);
});

it("areas come in order and the rest last", () => {
  const all = [shown({}), shown({ area: "Study" }), shown({ area: "Kitchen" })];
  expect(byArea(all).map(([area]) => area)).toEqual(["Kitchen", "Study", ""]);
});
