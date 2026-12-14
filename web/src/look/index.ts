import { useSyncExternalStore } from "react";
import { flushSync } from "react-dom";

/** The colours a theme gives. Everything else on the screen is mixed from them. */
export const COLOURS = ["ink", "paper", "tile", "side", "menu", "accent", "signal", "danger", "active", "energy"] as const;

export type Palette = Record<(typeof COLOURS)[number], string>;

export type Theme = { name: string; light: Palette; dark: Palette };

/** Whether the screen is light or dark, or does what the device does. */
export const MODES = ["system", "light", "dark"] as const;

export type Mode = (typeof MODES)[number];

export type Look = { theme: string; mode: Mode };

const FIRST = "graphite";
const PLAIN: Look = { theme: FIRST, mode: "system" };
const KEPT = "look";
const KEPT_STYLE = "look-style";
const SCHEMES = { system: "light dark", light: "light", dark: "dark" };

const files = import.meta.glob<Theme>("./themes/*.json", { import: "default", eager: true });

/** Every file in `themes` by its name, the one a new home starts with first. */
export const THEMES: Record<string, Theme> = Object.fromEntries(
  Object.entries(files)
    .map(([path, theme]): [string, Theme] => [path.slice("./themes/".length, -".json".length), theme])
    .sort(([one], [other]) => Number(other === FIRST) - Number(one === FIRST)),
);

/** The colours of a theme as properties of a style, each for light and for dark. */
export const paint = ({ light, dark }: Theme): Record<string, string> =>
  Object.fromEntries(COLOURS.map((colour) => [`--${colour}`, `light-dark(${light[colour]}, ${dark[colour]})`]));

const watchers = new Set<() => void>();
let worn = PLAIN;

/** A look that can be worn. A theme or a mode that is gone gives way to the first one. */
const known = (look: Partial<Look> | null | undefined): Look => ({
  theme: look?.theme && Object.hasOwn(THEMES, look.theme) ? look.theme : PLAIN.theme,
  mode: MODES.find((mode) => mode === look?.mode) ?? PLAIN.mode,
});

/** Puts a look on, and keeps it for the next start, before anybody is asked who they are. */
export function wear(look: Partial<Look> | null | undefined) {
  const next = known(look);
  const theme = THEMES[next.theme];
  const style = Object.entries({ "color-scheme": SCHEMES[next.mode], ...paint(theme) })
    .map(([name, value]) => `${name}: ${value}`)
    .join("; ");
  document.documentElement.style.cssText = style;
  for (const scheme of ["light", "dark"] as const) {
    const shown = next.mode === "system" ? scheme : next.mode;
    document.querySelector(`meta[name="theme-color"][media*="${scheme}"]`)?.setAttribute("content", theme[shown].paper);
  }
  localStorage.setItem(KEPT, JSON.stringify(next));
  localStorage.setItem(KEPT_STYLE, style);
  if (next.theme !== worn.theme || next.mode !== worn.mode) {
    worn = next;
    watchers.forEach((tell) => tell());
  }
}

/**
 * Changes the look because somebody asked for it. The whole screen fades from one to the other, and
 * nothing moves. A browser without view transitions, and a person who wants less motion, get it at
 * once.
 */
export function change(look: Look) {
  const isCalm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (!document.startViewTransition || isCalm) {
    wear(look);
    return;
  }
  const fade = document.startViewTransition(() => flushSync(() => wear(look)));
  fade.ready.catch(() => undefined);
}

/** The look this browser had last. */
export function lastLook(): Look {
  try {
    return known(JSON.parse(localStorage.getItem(KEPT) ?? "null") as Partial<Look> | null);
  } catch {
    return PLAIN;
  }
}

const watch = (tell: () => void) => {
  const system = matchMedia("(prefers-color-scheme: dark)");
  watchers.add(tell);
  system.addEventListener("change", tell);
  return () => {
    watchers.delete(tell);
    system.removeEventListener("change", tell);
  };
};

export const useLook = () => useSyncExternalStore(watch, () => worn);

/** Whether the screen is dark now, for what a style cannot choose. */
export const useDark = () =>
  useSyncExternalStore(watch, () =>
    worn.mode === "system" ? matchMedia("(prefers-color-scheme: dark)").matches : worn.mode === "dark",
  );
