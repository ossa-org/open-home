/* Written by crates/server/tests/words.rs from the words of the SDK. */

export type Meaning =
  | "battery"
  | "color"
  | "color-temperature"
  | "level"
  | "on-off"
  | "status"
  | "tone";

export type ActionMeaning =
  | "start"
  | "pause"
  | "stop"
  | "home";

export type Kind =
  | "light"
  | "sensor"
  | "switch"
  | "vacuum";

export type Tone =
  | "active"
  | "off"
  | "ready"
  | "waiting"
  | "warning";

export const TONES: readonly Tone[] = ["active","off","ready","waiting","warning"];
