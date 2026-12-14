import { useSyncExternalStore } from "react";
import { ask } from "../api";
import type { Shown, ThingRef } from "../types";

export type Things = { all: Map<string, Shown>; ready: boolean; connected: boolean };

const RETRY_MS = 3000;

let things: Things = { all: new Map(), ready: false, connected: true };
let source: EventSource | undefined;
let retry = 0;
let onSignedOut = () => {};
const listeners = new Set<() => void>();

export const keyOf = (plugin: string, thing: string) => `${plugin}/${thing}`;

function change(next: Partial<Things>) {
  things = { ...things, ...next };
  listeners.forEach((listener) => listener());
}

/** Follows the things of the home for as long as somebody is signed in. */
export function follow(signedOut: () => void) {
  onSignedOut = signedOut;
  source?.close();
  window.clearTimeout(retry);
  const stream = new EventSource("/api/changes");
  source = stream;
  stream.addEventListener("things", (event) => {
    const all = JSON.parse(event.data) as Shown[];
    change({
      all: new Map(all.map((shown) => [keyOf(shown.plugin, shown.thing.id), shown])),
      ready: true,
      connected: true,
    });
  });
  stream.addEventListener("thing", (event) => {
    const shown = JSON.parse(event.data) as Shown;
    change({ all: new Map(things.all).set(keyOf(shown.plugin, shown.thing.id), shown) });
  });
  stream.addEventListener("gone", (event) => {
    const at = JSON.parse(event.data) as ThingRef;
    const all = new Map(things.all);
    all.delete(keyOf(at.plugin, at.thing));
    change({ all });
  });
  stream.addEventListener("error", () => {
    change({ connected: false });
    if (stream.readyState === EventSource.CLOSED) {
      onSignedOut();
      retry = window.setTimeout(() => follow(onSignedOut), RETRY_MS);
    }
  });
}

export function unfollow() {
  source?.close();
  source = undefined;
  window.clearTimeout(retry);
  things = { all: new Map(), ready: false, connected: true };
}

export function useThings(): Things {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => things,
  );
}

export const write = (shown: Shown, property: string, value: unknown) =>
  ask("POST", "act", {
    plugin: shown.plugin,
    thing: shown.thing.id,
    do: { write: { property, value } },
  });

export const call = (shown: Shown, action: string, input: unknown = null) =>
  ask("POST", "act", {
    plugin: shown.plugin,
    thing: shown.thing.id,
    do: { call: { action, input } },
  });
