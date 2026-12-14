import { useState, type FormEvent } from "react";
import { ask } from "../api";
import { useWork } from "../hooks";
import { go } from "../router";
import { Toast } from "../Toast";
import type { Me } from "../types";
import { Group } from "./Group";

type AccountProps = { me: Me; version: string; onChange: () => Promise<void> };

export function Account({ me, version, onChange }: AccountProps) {
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const [isSaved, setSaved] = useState(false);
  const { busy, problem, run } = useWork();

  const save = async (event: FormEvent) => {
    event.preventDefault();
    setSaved(false);
    if (await run(() => ask("PUT", "password", { current, password }))) {
      setCurrent("");
      setPassword("");
      setSaved(true);
    }
  };

  const leave = () =>
    run(async () => {
      await ask("DELETE", "session");
      go("/", true);
      await onChange();
    });

  return (
    <>
      <Group>
        <div className="line">
          <strong>Name</strong>
          <span>{me.name}</span>
        </div>
        <div className="line">
          <strong>Open Home</strong>
          <span>{version}</span>
        </div>
        <button type="button" className="line line-action" disabled={busy} onClick={() => void leave()}>
          Sign out
        </button>
      </Group>
      <form onSubmit={(event) => void save(event)}>
        <Group title="Password">
          <input type="text" className="file" name="username" autoComplete="username" defaultValue={me.name} tabIndex={-1} aria-hidden="true" />
          <input
            className="line line-field"
            type="password"
            aria-label="Current password"
            placeholder="Current password"
            autoComplete="current-password"
            required
            value={current}
            onChange={(event) => setCurrent(event.target.value)}
          />
          <input
            className="line line-field"
            type="password"
            aria-label="New password"
            placeholder="New password"
            autoComplete="new-password"
            required
            minLength={8}
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
          <button type="submit" className="line line-action" disabled={busy}>
            Change password
          </button>
        </Group>
      </form>
      <Toast text={problem ?? (isSaved ? "Password changed" : undefined)} isProblem={problem !== undefined} />
    </>
  );
}
