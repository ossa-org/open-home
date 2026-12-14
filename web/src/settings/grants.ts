import type { AppLink, Grant, Shown, Target } from "../types";
import { labelOf } from "../things/describe";

/** A target as one text, for a select. */
export function keyOfTarget(target: Target): string {
  switch (target.on) {
    case "everything":
      return JSON.stringify(["everything"]);
    case "plugin":
      return JSON.stringify(["plugin", target.plugin]);
    case "area":
      return JSON.stringify(["area", target.area]);
    case "is":
      return JSON.stringify(["is", target.is]);
    case "thing":
      return JSON.stringify(["thing", target.plugin, target.thing]);
  }
}

export type TargetGroup = { name: string; options: { target: Target; name: string }[] };

const unique = (values: (string | undefined)[]) =>
  [...new Set(values.filter((value) => value !== undefined))].sort((left, right) => left.localeCompare(right));

/** Everything a rule can be about, from what is in the home now and what the role already names. */
export function targetsOf(apps: AppLink[], things: Shown[], grants: Grant[]): TargetGroup[] {
  const groups: TargetGroup[] = [
    { name: "Home", options: [{ target: { on: "everything" }, name: "Everything" }] },
    {
      name: "Plugins",
      options: apps.map((app) => ({ target: { on: "plugin", plugin: app.id }, name: app.name })),
    },
    {
      name: "Rooms",
      options: unique(things.map((shown) => shown.thing.area)).map((area) => ({
        target: { on: "area", area },
        name: area,
      })),
    },
    {
      name: "Kinds",
      options: unique(things.flatMap((shown) => shown.thing.is ?? [])).map((is) => ({
        target: { on: "is", is },
        name: `Every ${labelOf(is).toLowerCase()}`,
      })),
    },
    {
      name: "Components",
      options: things.map((shown) => ({
        target: { on: "thing", plugin: shown.plugin, thing: shown.thing.id },
        name: shown.thing.title,
      })),
    },
  ];
  const known = new Set(groups.flatMap((group) => group.options.map((one) => keyOfTarget(one.target))));
  const gone = grants.filter((grant) => !known.has(keyOfTarget(grant)));
  groups.push({
    name: "Not here now",
    options: gone.map((grant) => ({ target: grant, name: nameOf(grant) })),
  });
  return groups.filter((group) => group.options.length > 0);
}

function nameOf(target: Target): string {
  switch (target.on) {
    case "everything":
      return "Everything";
    case "plugin":
      return target.plugin;
    case "area":
      return target.area;
    case "is":
      return `Every ${labelOf(target.is).toLowerCase()}`;
    case "thing":
      return target.thing;
  }
}
