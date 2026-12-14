import { heard } from "../i18n";
import { useLoad } from "../hooks";
import { Skeleton } from "../Skeleton";
import { labelOf } from "../things/describe";
import { useThings } from "../things/store";
import type { AppLink, AuditEntry } from "../types";
import { Group } from "./Group";
import { dateOf } from "./words";

const REFRESH_MS = 5000;
const NAMES: Record<string, string> = {
  "settle in": "Create account",
  "add backup place": "Add backup location",
  "remove backup place": "Remove backup location",
  on: "Turn on or off",
};

/** Who did what, the newest first. */
const ASKED = "code asked";

export function Activity() {
  const { value: entries, problem } = useLoad<AuditEntry[]>("audit", REFRESH_MS);
  const { value: apps } = useLoad<AppLink[]>("apps");
  const { all } = useThings();
  const nameOf = (on: string) =>
    on === "open-home"
      ? "Open Home"
      : (all.get(on)?.thing.title ?? apps?.find((app) => app.id === on)?.name ?? labelOf(on));
  return (
    <Group>
      {!entries && <Skeleton problem={problem} rows={8} isTall />}
      {entries?.map((entry, at) => (
        <div key={`${entry.at}${at}`} className="line">
          <span className="line-text">
            <strong>{heard(NAMES[entry.what.replaceAll(/[-_]/g, " ")] ?? labelOf(entry.what))}</strong>
            <span>
              {entry.by}, {nameOf(entry.on)}
            </span>
          </span>
          <span className="line-text line-end">
            <time dateTime={entry.at}>{dateOf(entry.at)}</time>
            {entry.outcome !== "done" && (
              <span className={entry.outcome === ASKED ? undefined : "text-signal"}>{heard(labelOf(entry.outcome))}</span>
            )}
          </span>
        </div>
      ))}
    </Group>
  );
}
