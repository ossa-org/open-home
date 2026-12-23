import { read } from "../degrees";
import { heard, locale, t } from "../i18n";
import type { ActionSpec, Level, Property, Schema, Shown, Thing } from "../types";
import { TONES, type Meaning, type Tone } from "./words";

const LEVELS: Level[] = ["view", "control", "manage"];

export const reaches = (has: Level, needs: Level) => LEVELS.indexOf(has) >= LEVELS.indexOf(needs);

/** Turns a name from a program into a label: `cleaningTime` and `cleaning-time` both read well. */
export function labelOf(name: string, title?: string): string {
  if (title) {
    return heard(title);
  }
  const words = name
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/[-_.:]+/g, " ")
    .trim()
    .toLowerCase();
  return heard(words.charAt(0).toUpperCase() + words.slice(1));
}

export type Choice = { value: unknown; title: string };

/** The values to choose from, when the schema lists them. */
export function choicesOf(schema: Schema & { unit?: string }): Choice[] | undefined {
  if (schema.enum) {
    return schema.enum.map((value) => ({ value, title: wordsFor(value, schema) }));
  }
  const named = schema.oneOf?.filter((option) => "const" in option);
  return named?.length
    ? named.map((option) => ({ value: option.const, title: option.title ? heard(option.title) : wordsFor(option.const) }))
    : undefined;
}

/** What a form shows before anybody touched it. */
export function startOf(schema: Schema): unknown {
  if (schema.default !== undefined) {
    return schema.default;
  }
  const choices = choicesOf(schema);
  if (choices) {
    return choices[0]?.value;
  }
  switch (schema.type) {
    case "object":
      return Object.fromEntries(
        Object.entries(schema.properties ?? {})
          .map(([name, part]) => [name, startOf(part)] as const)
          .filter(([, value]) => value !== undefined),
      );
    case "boolean":
      return false;
    case "number":
    case "integer":
      return schema.minimum ?? 0;
    default:
      return undefined;
  }
}

export type Control = "switch" | "slider" | "warmth" | "color" | "choice" | "text" | "number" | "value";

/** What to draw for a property. The schema decides, and a known meaning only makes it nicer. */
export function controlOf(property: Property, has: Level): Control {
  if (!property.writable || !reaches(has, property.level ?? "control")) {
    return "value";
  }
  return inputOf(property, property.means);
}

export function inputOf(schema: Schema, means?: Meaning): Control {
  const isRange = schema.minimum !== undefined && schema.maximum !== undefined;
  if (choicesOf(schema)) {
    return "choice";
  }
  switch (schema.type) {
    case "boolean":
      return "switch";
    case "number":
    case "integer":
      return isRange ? (means === "color-temperature" ? "warmth" : "slider") : "number";
    case "object":
      return means === "color" && schema.properties?.hue && schema.properties.saturation
        ? "color"
        : "value";
    case "string":
      return "text";
    default:
      return "value";
  }
}

export function stepOf(schema: Schema): number {
  if (schema.multipleOf) {
    return schema.multipleOf;
  }
  const span = (schema.maximum ?? 100) - (schema.minimum ?? 0);
  return schema.type === "integer" || span >= 20 ? 1 : span / 100;
}

/** A value as people read it. */
export function wordsFor(value: unknown, property: Pick<Property, "unit" | "type" | "oneOf"> = {}): string {
  if (value === null || value === undefined || value === "") {
    return "–";
  }
  const title = property.oneOf?.find((option) => option.const === value)?.title;
  if (title) {
    return heard(title);
  }
  if (typeof value === "boolean") {
    return value ? t("Yes") : t("No");
  }
  if (typeof value === "number") {
    const [shown, unit] = read(value, property.unit);
    const isConverted = unit !== property.unit;
    const text = (isConverted ? Math.round(shown) + 0 : shown).toLocaleString(locale(), { maximumFractionDigits: 1 });
    return unit ? (/^[%°]/.test(unit) ? `${text}${unit}` : `${text} ${unit}`) : text;
  }
  return typeof value === "string" ? labelOf(value) : JSON.stringify(value);
}

/** The property with a meaning, and its value. */
export function meaning(thing: Thing, means: Meaning) {
  const found = Object.entries(thing.properties ?? {}).find(([, property]) => property.means === means);
  if (!found) {
    return undefined;
  }
  const [name, property] = found;
  return { name, property, value: thing.values?.[name] };
}

/** What can be asked of a thing now, by somebody with this level. */
export function actionsOf({ thing, level }: Shown): [string, ActionSpec][] {
  return Object.entries(thing.actions ?? {})
    .filter(([, action]) => reaches(level, action.level ?? "control"))
    .map(([name, action]) => [name, { ...action, title: heard(action.title) }]);
}

const ORDER: (Meaning | undefined)[] = ["on-off", "level", "color-temperature", "color"];

/** Whether a value has parts, so that only a control made for it can show it. */
export const hasParts = ({ type }: Schema) => type === "object" || type === "array";

/** Properties worth a row, the ones with a known meaning first. */
export function rowsOf(thing: Thing): [string, Property][] {
  const place = (property: Property) => {
    const at = ORDER.indexOf(property.means);
    return at < 0 ? ORDER.length : at;
  };
  return Object.entries(thing.properties ?? {})
    .filter(([, property]) => property.writable || !(property.secret || hasParts(property)))
    .filter(([, property]) => property.means !== "status" && property.means !== "tone")
    .sort(([, left], [, right]) => place(left) - place(right));
}

/** One line about a thing, with how urgent it is. */
export function statusOf(thing: Thing): { text: string; tone: Tone } {
  if (thing.available === false) {
    return { text: t("Not reachable"), tone: "off" };
  }
  const status = meaning(thing, "status");
  const tone = TONES.find((known) => known === meaning(thing, "tone")?.value);
  if (typeof status?.value === "string" && status.value) {
    return { text: heard(status.value), tone: tone ?? "ready" };
  }
  const power = meaning(thing, "on-off");
  if (power) {
    const level = meaning(thing, "level");
    const words = power.value && level ? wordsFor(level.value, level.property) : power.value ? t("On") : t("Off");
    return { text: words, tone: power.value ? "ready" : "off" };
  }
  return { text: thing.area ?? "", tone: tone ?? "ready" };
}

/** The color a lamp gives, or nothing when it is dark. */
export function lightOf(thing: Thing): string | undefined {
  const power = meaning(thing, "on-off");
  if (!power?.value || thing.available === false) {
    return undefined;
  }
  const level = Number(meaning(thing, "level")?.value ?? 100);
  const strength = 55 + 0.45 * Math.min(100, Math.max(0, level));
  const color = meaning(thing, "color")?.value as { hue: number; saturation: number } | undefined;
  const warmth = meaning(thing, "color-temperature")?.value;
  const base = color
    ? `hsl(${color.hue} ${color.saturation}% ${Math.round(72 - color.saturation * 0.14)}%)`
    : warmthColor(typeof warmth === "number" ? warmth : 2900);
  return `color-mix(in srgb, ${base} ${Math.round(strength)}%, var(--paper))`;
}

/** How light of a temperature in kelvins looks, from a candle to a clear sky. */
export function warmthColor(kelvins: number): string {
  const share = Math.min(1, Math.max(0, (kelvins - 2000) / 4500));
  return share < 0.5
    ? `color-mix(in srgb, #fff4e2 ${Math.round(share * 200)}%, #ffb45c)`
    : `color-mix(in srgb, #cfe2ff ${Math.round((share - 0.5) * 200)}%, #fff4e2)`;
}

/** What a thing that only measures says first: the temperature, or else its only number. Which of several matters, nobody said. */
function measured(thing: Thing): [number, Property] | undefined {
  const found = Object.entries(thing.properties ?? {}).filter(
    ([name, property]) =>
      !property.writable &&
      property.means !== "battery" &&
      typeof thing.values?.[name] === "number",
  );
  const [name, property] = found.find(([, { unit }]) => unit?.startsWith("°")) ?? (found.length === 1 ? found[0] : undefined) ?? [];
  return name && property ? [thing.values?.[name] as number, property] : undefined;
}

export function readingOf(thing: Thing): string | undefined {
  const found = measured(thing);
  return found && wordsFor(...found);
}

/** The reading for where there is room for three or four characters, such as 21° or 48%. */
export function shortReadingOf(thing: Thing): string | undefined {
  const [value, { unit = "" }] = measured(thing) ?? [0, { unit: "none" } as Property];
  const sign = /^[%°]/.exec(unit)?.[0];
  return sign && wordsFor(Math.round(read(value, unit)[0]) + 0, { unit: sign });
}

/** Things by their area, in the order of the alphabet, with the ones without an area last. */
export function byArea(all: Shown[]): [string, Shown[]][] {
  const areas = new Map<string, Shown[]>();
  for (const shown of all) {
    const area = shown.thing.area ?? "";
    areas.set(area, [...(areas.get(area) ?? []), shown]);
  }
  return [...areas].sort(([left], [right]) =>
    left && right ? left.localeCompare(right) : left ? -1 : right ? 1 : 0,
  );
}
