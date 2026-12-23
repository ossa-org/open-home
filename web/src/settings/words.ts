import { locale, t, word } from "../i18n";
import type { Every, Health, Level, Role } from "../types";
import type { Tone } from "../things/words";

export const EVERY: [Every, string][] = [
  ["day", word("Every day")],
  ["week", word("Every week")],
  ["never", word("Never")],
];

export const LEVEL: [Level, string][] = [
  ["view", word("See")],
  ["control", word("Use")],
  ["manage", word("Manage")],
];

export function healthOf(health: Health): { text: string; tone: Tone } {
  switch (health.state) {
    case "running":
      return { text: t("Running"), tone: "ready" };
    case "starting":
      return { text: t("Starting"), tone: "waiting" };
    case "degraded":
      return { text: t("Not responding"), tone: "warning" };
    case "failing":
      return { text: t("Failed to start"), tone: "warning" };
    case "stopped":
      return { text: t("Off"), tone: "off" };
  }
}

const DATE = { dateStyle: "medium", timeStyle: "short" } as const;
const TIME = { hour: "2-digit", minute: "2-digit", second: "2-digit" } as const;

export const dateOf = (text: string | number) => new Intl.DateTimeFormat(locale(), DATE).format(new Date(text));
export const dayOf = (seconds: number) =>
  new Intl.DateTimeFormat(locale(), { dateStyle: "medium" }).format(seconds * 1000);
const NOW_SECONDS = 300;
const DAY_SECONDS = 86_400;
const WEEK_DAYS = 7;

/** When something last happened: now, today, yesterday, a few days ago, and a date after a week. */
export function sinceOf(seconds: number, now = Date.now() / 1000): string {
  const ago = Math.max(0, now - seconds);
  if (ago < NOW_SECONDS) {
    return t("Now");
  }
  const days = Math.floor(ago / DAY_SECONDS);
  if (days >= WEEK_DAYS) {
    return dayOf(seconds);
  }
  return new Intl.RelativeTimeFormat(locale(), { numeric: "auto" }).format(-days, "day");
}

export const timeOf = (text: string) => new Intl.DateTimeFormat(locale(), TIME).format(new Date(text));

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
  return `${value.toLocaleString(locale(), { maximumFractionDigits: value < 10 && unit > 0 ? 1 : 0 })} ${units[unit]}`;
}

const FIRST_ROLES: Record<string, string> = { administrator: word("Administrator"), family: word("Family") };

/** The name of a role. The ones of a new home are translated until somebody renames them. */
export const roleName = ({ id, name }: Pick<Role, "id" | "name">) => (FIRST_ROLES[id] === name ? t(name) : name);
