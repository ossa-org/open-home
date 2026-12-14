import { useState, type FormEvent } from "react";
import { ask } from "../api";
import { Dialog } from "../Dialog";
import { useLoad, useWork } from "../hooks";
import { useThings } from "../things/store";
import type { AppLink, Grant, Level, Role, Target } from "../types";
import { keyOfTarget, targetsOf } from "./grants";
import { LEVEL } from "./words";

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
    <Dialog label={role?.name ?? "Add role"} onClose={onClose}>
      <form className="dialog-form" onSubmit={save}>
        <h2>{role ? role.name : "Add role"}</h2>
        <input
          className="field"
          aria-label="Name"
          placeholder="Name"
          autoComplete="off"
          required
          maxLength={40}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <ul className="steps grants">
          {grants.map((grant, at) => (
            <li key={at}>
              <select
                aria-label="What"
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
                aria-label="Level"
                value={grant.level}
                onChange={(event) => change(at, { ...grant, level: event.target.value as Level })}
              >
                {LEVEL.map(([level, words]) => (
                  <option key={level} value={level}>
                    {words}
                  </option>
                ))}
              </select>
              <button
                type="button"
                className="step-remove"
                onClick={() => setGrants((before) => before.filter((_, index) => index !== at))}
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
        <button type="button" className="push push-wide" onClick={() => setGrants((before) => [...before, FIRST])}>
          Add rule
        </button>
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-actions">
          {role ? (
            <button
              type="button"
              className="push"
              disabled={busy}
              onClick={() => void finish(() => ask("DELETE", `roles/${role.id}`))}
            >
              Remove
            </button>
          ) : (
            <button type="button" className="push" onClick={onClose}>
              Cancel
            </button>
          )}
          <button type="submit" className="push push-main" disabled={busy}>
            Save
          </button>
        </div>
      </form>
    </Dialog>
  );
}
