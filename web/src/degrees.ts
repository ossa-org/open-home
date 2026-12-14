import { useSyncExternalStore } from "react";

/** What temperatures are shown in. Plugins always send what they measured, and the screen converts. */
export const DEGREES = { celsius: "°C", fahrenheit: "°F" } as const;

export type Degrees = keyof typeof DEGREES;

const KEPT = "degrees";
const watchers = new Set<() => void>();
let used: Degrees | undefined;

const isKnown = (name: string | null | undefined): name is Degrees => !!name && Object.hasOwn(DEGREES, name);

/**
 * What people around here use. Many browsers elsewhere say that they are American, so the clock has
 * to agree.
 */
function usual(): Degrees {
  const isAmerican = navigator.language === "en-US";
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone ?? "";
  return isAmerican && /^(America|US)\/|^Pacific\/Honolulu$/.test(zone) ? "fahrenheit" : "celsius";
}

export function degrees(): Degrees {
  const kept = localStorage.getItem(KEPT);
  used ??= isKnown(kept) ? kept : usual();
  return used;
}

/** Uses what the person chose, or what is usual here when nothing was chosen. */
export function measureIn(next: string | null | undefined) {
  if (isKnown(next)) {
    localStorage.setItem(KEPT, next);
  } else {
    localStorage.removeItem(KEPT);
  }
  used = isKnown(next) ? next : usual();
  watchers.forEach((tell) => tell());
}

const watch = (tell: () => void) => {
  watchers.add(tell);
  return () => void watchers.delete(tell);
};

export const useDegrees = () => useSyncExternalStore(watch, degrees);

const toFahrenheit = (value: number) => value * 1.8 + 32;
const toCelsius = (value: number) => (value - 32) / 1.8;

/** A measured value with its unit, the way this person reads it. Only temperatures change. */
export function read(value: number, unit: string | undefined): [number, string | undefined] {
  const wanted = DEGREES[degrees()];
  if ((unit !== DEGREES.celsius && unit !== DEGREES.fahrenheit) || unit === wanted) {
    return [value, unit];
  }
  return [unit === DEGREES.celsius ? toFahrenheit(value) : toCelsius(value), wanted];
}

/** The way back, for a value that a person typed. */
export function typed(value: number, unit: string | undefined): number {
  const [, shown] = read(0, unit);
  if (shown === unit) {
    return value;
  }
  const exact = unit === DEGREES.celsius ? toCelsius(value) : toFahrenheit(value);
  return Math.round(exact * 10) / 10;
}
