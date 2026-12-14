import { expect, it } from "vitest";
import type { Grant, Shown } from "../types";
import { keyOfTarget, targetsOf } from "./grants";

const lamp: Shown = {
  plugin: "hue",
  level: "manage",
  thing: { id: "a", title: "Desk lamp", area: "Study", is: ["light"] },
};

it("offers what is in the home", () => {
  const groups = targetsOf([{ id: "hue", name: "Open Hue", view: true }], [lamp, lamp], []);
  expect(groups.map((group) => [group.name, group.options.length])).toEqual([
    ["Home", 1],
    ["Plugins", 1],
    ["Rooms", 1],
    ["Kinds", 1],
    ["Components", 2],
  ]);
});

it("keeps a rule about something that is away", () => {
  const grant: Grant = { on: "area", area: "Attic", level: "view" };
  const groups = targetsOf([], [lamp], [grant]);
  expect(groups.at(-1)).toMatchObject({ name: "Not here now", options: [{ name: "Attic" }] });
});

it("tells targets with the same name apart", () => {
  expect(keyOfTarget({ on: "area", area: "x" })).not.toBe(keyOfTarget({ on: "is", is: "x" }));
});
