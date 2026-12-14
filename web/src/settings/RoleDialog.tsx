import { useState, type FormEvent } from "react";
import { ask } from "../api";
import { Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { useThings } from "../things/store";
import type { AppLink, Grant, Level, Role, Target } from "../types";
import { keyOfTarget, targetsOf } from "./grants";
import { LEVEL, roleName } from "./words";
import { t } from "../i18n";
import { ending, field, form, plates, problemText, push, stepRemove } from "../styles";

const FIRST: Grant = { on: "everything", level: "view" };

/** What a role is about: a list of rules, each for one target with one level. */
export function RoleDialog({ role, onClose }: { role?: Role; onClose: () => void }) {
  const { all } = useThings();
  const { value: apps } = useLoad<AppLink[]>("apps");
  const [name, setName] = useState(role?.name ?? "");
  const [grants, setGrants] = useState<Grant[]>(role?.grants ?? [FIRST]);
  const { busy, problem, run } = useWork();
  const groups = targetsOf(apps ?? [], [...all.values()], role?.grants ?? []);
  const targets = new Map<string, Target>(
    groups.flatMap((group) => group.options.map((one) => [keyOfTarget(one.target), one.target])),
  );

  const change = (at: number, grant: Grant) =>
    setGrants((before) => before.map((one, index) => (index === at ? grant : one)));

  const finish = async (work: () => Promise<unknown>) => {
    if (await run(work)) {
      onClose();
    }
  };

  const save = (event: FormEvent) => {
    event.preventDefault();
    void finish(() =>
      ask(role ? "PUT" : "POST", role ? `roles/${role.id}` : "roles", { name, grants }),
    );
  };

  return (
    <Dialog label={role ? roleName(role) : t("Add role")} onClose={onClose}>
      <form className={form} onSubmit={save}>
        <h2>{role ? roleName(role) : t("Add role")}</h2>
        <input
          className={field}
          aria-label={t("Name")}
          placeholder={t("Name")}
          autoComplete="off"
          required
          maxLength={40}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <ul className={`${plates} *:grid *:grid-cols-2 *:gap-2`}>
          {grants.map((grant, at) => (
            <li key={at}>
              <select
                className="mt-3 ml-3 w-[calc(100%-12px)] max-w-none"
                aria-label={t("What")}
                value={keyOfTarget(grant)}
                onChange={(event) => {
                  const target = targets.get(event.target.value);
                  if (target) {
                    change(at, { ...target, level: grant.level });
                  }
                }}
              >
                {groups.map((group) => (
                  <optgroup key={group.name} label={group.name}>
                    {group.options.map((one) => (
                      <option key={keyOfTarget(one.target)} value={keyOfTarget(one.target)}>
                        {one.name}
                      </option>
                    ))}
                  </optgroup>
                ))}
              </select>
              <select
                className="mt-3 w-[calc(100%-12px)] max-w-none"
                aria-label={t("Level")}
                value={grant.level}
                onChange={(event) => change(at, { ...grant, level: event.target.value as Level })}
              >
                {LEVEL.map(([level, words]) => (
                  <option key={level} value={level}>
                    {t(words)}
                  </option>
                ))}
              </select>
              <button
                type="button"
                className={stepRemove}
                onClick={() => setGrants((before) => before.filter((_, index) => index !== at))}
              >
                {t("Remove")}
              </button>
            </li>
          ))}
        </ul>
        <button type="button" className={push("plain", true)} onClick={() => setGrants((before) => [...before, FIRST])}>
          {t("Add rule")}
        </button>
        <p className={problemText} role="alert">
          {problem}
        </p>
        <div className={ending}>
          {role ? (
            <button
              type="button"
              className={push("remove")}
              disabled={busy}
              onClick={() => void finish(() => ask("DELETE", `roles/${role.id}`))}
            >
              {t("Remove")}
            </button>
          ) : (
            <button type="button" className={push()} onClick={onClose}>
              {t("Cancel")}
            </button>
          )}
          <button type="submit" className={push("main")} disabled={busy}>
            {t("Save")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
