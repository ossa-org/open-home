import { useState, type FormEvent } from "react";
import { ask } from "./api";
import { useWork } from "./hooks";
import { Logo } from "./Logo";

/** The door: the first person settles in, everybody after that signs in. */
export function Entrance({ settled, onEnter }: { settled: boolean; onEnter: () => Promise<void> }) {
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const { busy, problem, run } = useWork();

  const enter = (event: FormEvent) => {
    event.preventDefault();
    void run(async () => {
      await ask("POST", settled ? "session" : "settle-in", { name, password });
      await onEnter();
    });
  };

  return (
    <main className="entrance">
      <form onSubmit={enter}>
        <Logo size={72} />
        <h1>{"Open Home"}</h1>
        {!settled && <p>Create the administrator account</p>}
        <input
          className="field"
          name="username"
          aria-label="Name"
          placeholder="Name"
          autoComplete="username"
          autoCapitalize="words"
          required
          maxLength={40}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <input
          className="field"
          name="password"
          type="password"
          aria-label="Password"
          placeholder="Password"
          autoComplete={settled ? "current-password" : "new-password"}
          required
          minLength={settled ? undefined : 8}
          value={password}
          onChange={(event) => setPassword(event.target.value)}
        />
        <button type="submit" className="push push-main push-wide" disabled={busy}>
          {settled ? "Sign in" : "Create account"}
        </button>
        <p className="problem" role="alert">
          {problem}
        </p>
      </form>
    </main>
  );
}
