import { heard, t } from "../i18n";
import { actionsOf, choicesOf, controlOf, labelOf, reaches, rowsOf, byArea, meaning, startOf } from "../things/describe";
import { keyOf } from "../things/store";
import type { AppLink, Board, Schema, Shown, ThingRef, Widget, WidgetSize } from "../types";

export const HOME = "home";

/** One thing that a button does. It calls an action or writes a property. */
export type Step = ThingRef & { action?: string; property?: string; input?: unknown };

export type CardConfig = { title?: string; tap?: string; actions?: string[] };
export type ButtonConfig = { title?: string; icon?: string; confirm?: boolean; steps: Step[] };
export type ValueConfig = { title?: string; property?: string; locked?: boolean };
export type ViewConfig = { view: string; settings?: Record<string, unknown> };
export type HeadingConfig = { title?: string };

type Things = Map<string, Shown>;

const SIZES: Record<string, WidgetSize[]> = {
  card: ["small", "mini", "wide", "large"],
  button: ["mini", "small"],
  value: ["small", "mini", "wide"],
  heading: [],
};

export const thingOf = (widget: Widget, all: Things) =>
  widget.thing && all.get(keyOf(widget.thing.plugin, widget.thing.thing));

export const refOf = (shown: Shown): ThingRef => ({ plugin: shown.plugin, thing: shown.thing.id });

export const specOf = (widget: Widget, shown?: Shown) =>
  widget.kind === "view" ? shown?.thing.widgets?.[(widget.config as ViewConfig).view] : undefined;

/** The sizes a widget can have, the best one first. */
export const sizesOf = (widget: Widget, shown?: Shown): WidgetSize[] =>
  SIZES[widget.kind] ?? specOf(widget, shown)?.sizes ?? [];

export const newId = () => crypto.getRandomValues(new Uint32Array(2)).join("-");

/**
 * A board for somebody who has not made one: everything there is, by area. What has no area comes
 * first, so it does not seem to be in the area before it. Areas with one thing each get no headings.
 */
export function automatic(all: Shown[]): Widget[] {
  const groups = byArea(all).sort(([left], [right]) => Number(left !== "") - Number(right !== ""));
  const named = groups.length > 1 && all.length >= 2 * groups.length;
  return groups.flatMap(([area, things]) => [
    ...(named && area
      ? [{ id: `area-${newId()}`, kind: "heading", size: "wide" as const, config: { title: area } }]
      : []),
    ...things.map((shown) => card(shown)),
  ]);
}

const card = (shown: Shown): Widget => ({
  id: newId(),
  kind: "card",
  size: "small",
  thing: refOf(shown),
  config: {},
});

/** The boards of a person. The first one is always there, and nobody has to make it. */
export function withHome(kept: Board[]): Board[] {
  const home = kept.find((board) => board.id === HOME) ?? { id: HOME, name: t("Home"), widgets: [] };
  return [home, ...kept.filter((board) => board.id !== HOME)];
}

/** Puts a widget in the place of another one. The ones between make room. */
export function move(widgets: Widget[], id: string, to: number): Widget[] {
  const from = widgets.findIndex((widget) => widget.id === id);
  if (from < 0 || to < 0 || to >= widgets.length || from === to) {
    return widgets;
  }
  const rest = widgets.filter((widget) => widget.id !== id);
  return [...rest.slice(0, to), widgets[from], ...rest.slice(to)];
}

export type Doable = {
  key: string;
  title: string;
  schema?: Schema;
  ready: boolean;
  isPower?: boolean;
  step: Omit<Step, "plugin" | "thing">;
};

/** Everything a button can do with a thing. */
export function doablesOf(shown: Shown): Doable[] {
  const actions = actionsOf(shown).map(([action, spec]) => ({
    key: `action:${action}`,
    title: spec.title,
    schema: spec.input,
    ready: spec.ready !== false,
    step: { action },
  }));
  const properties = rowsOf(shown.thing)
    .filter(([, property]) => controlOf(property, shown.level) !== "value")
    .map(([property, spec]) => ({
      key: `property:${property}`,
      title: spec.means === "on-off" ? t("Turn on or off") : labelOf(property, spec.title),
      schema: spec,
      ready: true,
      isPower: spec.means === "on-off",
      step: { property },
    }));
  return [...actions, ...properties];
}

export const keyOfStep = (step: Step) =>
  step.action === undefined ? `property:${step.property}` : `action:${step.action}`;

export const doableOf = (step: Step, all: Things) => {
  const shown = all.get(keyOf(step.plugin, step.thing));
  return shown && doablesOf(shown).find((doable) => doable.key === keyOfStep(step));
};

/** A step that can be done as it is, with everything it takes filled in. */
export function stepFor(shown: Shown, doable: Doable): Step {
  const { schema } = doable;
  const now = doable.step.property && shown.thing.values?.[doable.step.property];
  const input = now === undefined || now === "" ? schema && startOf(schema) : now;
  return { ...refOf(shown), ...doable.step, ...(schema ? { input } : {}) };
}

function wordOf(value: unknown, schema: Schema): string | undefined {
  if (typeof value === "boolean") {
    return value ? t("On") : t("Off");
  }
  return choicesOf(schema)?.find((choice) => choice.value === value)?.title;
}

/** What a step does, in a few words: `Clean a room: Kitchen`. */
export function wordsOfStep(step: Step, all: Things): string {
  const doable = doableOf(step, all);
  if (!doable) {
    return labelOf(step.action ?? step.property ?? "");
  }
  const { schema, title } = doable;
  if (schema?.type === "boolean") {
    if (doable.isPower) {
      return step.input ? t("Turn on") : t("Turn off");
    }
    return `${title}: ${wordOf(step.input, schema)}`;
  }
  const parts = schema?.properties
    ? Object.entries(schema.properties).map(([name, part]) =>
        wordOf((step.input as Record<string, unknown> | undefined)?.[name], part),
      )
    : schema
      ? [wordOf(step.input, schema) ?? (typeof step.input === "number" ? String(step.input) : undefined)]
      : [];
  const known = parts.filter((part) => part !== undefined);
  return known.length > 0 ? `${title}: ${known.join(", ")}` : title;
}

/** Why a button cannot work now, or nothing when it can. */
export function obstacleOf(steps: Step[], all: Things): string | undefined {
  if (steps.length === 0) {
    return t("No action");
  }
  for (const step of steps) {
    const shown = all.get(keyOf(step.plugin, step.thing));
    if (!shown || shown.thing.available === false) {
      return t("Offline");
    }
    if (!doableOf(step, all)?.ready) {
      return t("Unavailable");
    }
  }
  return undefined;
}

/** The property a new widget shows: the first that can be changed, or the first there is. */
export function propertyOf(shown: Shown | undefined, wanted?: string) {
  const rows = shown ? rowsOf(shown.thing).filter(([, property]) => !property.secret) : [];
  return (
    rows.find(([name]) => name === wanted) ??
    (wanted === undefined ? rows.find(([, { writable, means }]) => writable && means !== "on-off") ?? rows[0] : undefined)
  );
}

/** Whether a tap on the picture can turn the thing on and off. */
export function switchOf({ thing, level }: Shown) {
  const power = meaning(thing, "on-off");
  return power?.property.writable && reaches(level, power.property.level ?? "control") ? power : undefined;
}

export function titleOf(widget: Widget, all: Things): string {
  const { title } = widget.config as { title?: string };
  if (title) {
    return title;
  }
  const shown = thingOf(widget, all);
  switch (widget.kind) {
    case "button": {
      const steps = (widget.config as ButtonConfig).steps ?? [];
      const more = steps.length > 1 ? ` ${t("and {{count}} more", { count: steps.length - 1 })}` : "";
      return steps.length > 0 ? wordsOfStep(steps[0], all) + more : t("Button");
    }
    case "value": {
      const found = propertyOf(shown, (widget.config as ValueConfig).property);
      return found ? labelOf(found[0], found[1].title) : t("Value");
    }
    case "heading":
      return t("Group");
    case "view":
      return heard(specOf(widget, shown)?.title ?? "") || t("Widget");
    default:
      return shown?.thing.title ?? t("Component");
  }
}

export type Offered = { key: string; plugin?: string; title: string; text: string; make: () => Widget };

const widget = (kind: string, size: WidgetSize, config: object, thing?: Shown): Widget => ({
  id: newId(),
  kind,
  size,
  ...(thing ? { thing: refOf(thing) } : {}),
  config: config as Record<string, unknown>,
});

/** What can be put on a board, the widgets of the plugins first. Things that share a widget offer it once. */
export function offersOf(all: Things): Offered[] {
  const things = [...all.values()];
  const views = new Map<string, Offered>();
  for (const shown of things) {
    for (const [view, spec] of Object.entries(shown.thing.widgets ?? {})) {
      const key = keyOf(shown.plugin, view);
      if (!views.has(key)) {
        views.set(key, {
          key,
          plugin: shown.plugin,
          title: heard(spec.title),
          text: spec.description ? heard(spec.description) : shown.thing.title,
          make: () => widget("view", spec.sizes[0], { view, settings: spec.config ? startOf(spec.config) : {} }, shown),
        });
      }
    }
  }
  const offers = [...views.values()];
  const able = things.find((shown) => doablesOf(shown).some(({ ready }) => ready)) ?? things.find((shown) => doablesOf(shown).length);
  const telling = things.find((shown) => propertyOf(shown));
  if (things.length > 0) {
    offers.push({
      key: "card",
      title: t("Component"),
      text: t("State and controls"),
      make: () => widget("card", "small", {}, things[0]),
    });
  }
  if (able) {
    const doables = doablesOf(able);
    const first = doables.find(({ ready }) => ready) ?? doables[0];
    offers.push({
      key: "button",
      title: t("Button"),
      text: t("One or more actions"),
      make: () => widget("button", "mini", { steps: [stepFor(able, first)] }),
    });
  }
  if (telling) {
    offers.push({
      key: "value",
      title: t("Value"),
      text: t("Number, switch or slider"),
      make: () => widget("value", "small", {}, telling),
    });
  }
  offers.push({
    key: "heading",
    title: t("Group"),
    text: t("A name for the widgets under it"),
    make: () => widget("heading", "wide", { title: t("Room") }),
  });
  return offers;
}

/** The offers under the names of their plugins, and what the portal brings itself at the end. */
export function groupsOf(offers: Offered[], apps: AppLink[]): [string, Offered[]][] {
  const groups = new Map<string | undefined, Offered[]>();
  for (const offer of offers) {
    groups.set(offer.plugin, [...(groups.get(offer.plugin) ?? []), offer]);
  }
  const nameOf = (plugin?: string) => (plugin === undefined ? "Open Home" : (apps.find(({ id }) => id === plugin)?.name ?? plugin));
  return [...groups].map(([plugin, own]) => [nameOf(plugin), own]);
}

/** Where the page of a widget is, inside the view of its plugin. */
export function pathOf(view: string, settings: unknown, size: WidgetSize): string {
  const url = new URL(view, "http://view");
  url.searchParams.set("config", JSON.stringify(settings ?? {}));
  url.searchParams.set("size", size);
  return url.pathname.slice(1) + url.search;
}
