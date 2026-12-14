import type { Every, Health, Level } from "../types";
import type { Tone } from "../things/words";

export const EVERY: [Every, string][] = [
  ["day", "Every day"],
  ["week", "Every week"],
  ["never", "Never"],
];

export const LEVEL: [Level, string][] = [
  ["view", "See"],
  ["control", "Use"],
  ["manage", "Manage"],
];

export function healthOf(health: Health): { text: string; tone: Tone } {
  switch (health.state) {
    case "running":
      return { text: "Running", tone: "ready" };
    case "starting":
      return { text: "Starting", tone: "waiting" };
    case "degraded":
      return { text: "Not responding", tone: "warning" };
    case "failing":
      return { text: "Failed to start", tone: "warning" };
    case "stopped":
      return { text: "Off", tone: "off" };
  }
}

const DATE = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const TIME = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });

export const dateOf = (text: string | number) => DATE.format(new Date(text));
export const timeOf = (text: string) => TIME.format(new Date(text));

/** The time in the name of a backup, `2026-12-13T21-03-11-123Z.openhome`. */
export function backupTime(name: string): string {
  const parts = /^(\d{4}-\d\d-\d\d)T(\d\d)-(\d\d)-(\d\d)/.exec(name);
  return parts ? dateOf(`${parts[1]}T${parts[2]}:${parts[3]}:${parts[4]}Z`) : name;
}

export function sizeOf(bytes: number): string {
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value.toLocaleString(undefined, { maximumFractionDigits: value < 10 && unit > 0 ? 1 : 0 })} ${units[unit]}`;
}
