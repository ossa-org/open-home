import { useCallback, useEffect, useState, type FormEvent } from "react";
import { ask } from "../api";
import { useWork } from "../hooks";
import { language, speak, t } from "../i18n";
import { LanguageSelect } from "../LanguageSelect";
import { Logo } from "../Logo";
import type { StateOfHome } from "../types";
import { Check } from "./Check";
import { CodeField, useCode } from "./CodeField";
import { NewPassword } from "./NewPassword";
import { canUsePasskeys, enterWithPasskey } from "./passkeys";
import { prepare, solved } from "./puzzle";
import { field, problemText, push } from "../styles";

const DOOR = "grid w-[min(300px,100vw-2*var(--edge))] justify-items-center gap-3";

/** The door: the first person settles in, everybody after that signs in. */
export function Entrance({ home }: { home: StateOfHome }) {
  const [pass, setPass] = useState<string>();
  return (
    <main className="grid min-h-dvh flex-1 place-content-center justify-items-center gap-6 px-(--edge) py-6 text-center text-soft">
      {pass ? (
        <SecondStep pass={pass} onBack={() => setPass(undefined)} />
      ) : home.settled ? (
        <SignIn hasPasskeys={home.passkeys && canUsePasskeys()} onCode={setPass} />
      ) : (
        <SettleIn />
      )}
    </main>
  );
}

type NameFieldProps = { value: string; onChange: (name: string) => void };

const NameField = ({ value, onChange }: NameFieldProps) => (
  <input
    className={field}
    name="username"
    aria-label={t("Name")}
    placeholder={t("Name")}
    autoComplete="username"
    autoCapitalize="words"
    required
    maxLength={40}
    value={value}
    onChange={(event) => onChange(event.target.value)}
  />
);

function SettleIn() {
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const { busy, problem, run, clear } = useWork();

  const enter = (event: FormEvent) => {
    event.preventDefault();
    void run(() => ask("POST", "settle-in", { name, password, language: language() }));
  };

  return (
    <form className={DOOR} onSubmit={enter} onChange={clear}>
      <Logo size={72} />
      <h1 className="my-2 text-2xl text-normal">Open Home</h1>
      <p className="text-balance">{t("Create the administrator account")}</p>
      <NameField value={name} onChange={setName} />
      <NewPassword label={t("Password")} name={name} value={password} onChange={setPassword} />
      <button type="submit" className={push("main", true)} disabled={busy}>
        {t("Create account")}
      </button>
      <p className={problemText} role="alert">
        {problem}
      </p>
      <LanguageSelect disabled={busy} onChange={(next) => void speak(next)} />
    </form>
  );
}

type SignInProps = { hasPasskeys: boolean; onCode: (pass: string) => void };

function SignIn({ hasPasskeys, onCode }: SignInProps) {
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const { busy, problem, run, clear } = useWork();

  const [isSolved, setSolved] = useState(false);
  const check = useCallback(() => {
    setSolved(false);
    prepare().then(
      () => setSolved(true),
      () => undefined,
    );
  }, []);

  useEffect(check, [check]);

  const enter = async (event: FormEvent) => {
    event.preventDefault();
    await run(async () => {
      const puzzle = await solved();
      const next = await ask<{ pass: string } | undefined>("POST", "session", { name, password, puzzle });
      if (next) {
        onCode(next.pass);
      }
    });
    check();
  };

  return (
    <form className={DOOR} onSubmit={(event) => void enter(event)} onChange={clear}>
      <Logo size={72} />
      <h1 className="my-2 text-2xl text-normal">Open Home</h1>
      <NameField value={name} onChange={setName} />
      <input
        className={field}
        name="password"
        type="password"
        aria-label={t("Password")}
        placeholder={t("Password")}
        autoComplete="current-password"
        required
        value={password}
        onChange={(event) => setPassword(event.target.value)}
      />
      <Check isSolved={isSolved} disabled={busy} />
      <button type="submit" className={push("main", true)} disabled={busy}>
        {busy ? t("Checking") : t("Sign in")}
      </button>
      {hasPasskeys && (
        <button type="button" className={push("plain", true)} disabled={busy} onClick={() => void run(enterWithPasskey)}>
          {t("Use a passkey")}
        </button>
      )}
      <p className={problemText} role="alert">
        {problem}
      </p>
    </form>
  );
}

function SecondStep({ pass, onBack }: { pass: string; onBack: () => void }) {
  const { code, setCode, isRecovery, swap } = useCode();
  const { busy, problem, run, clear } = useWork();

  const enter = (event: FormEvent) => {
    event.preventDefault();
    void run(() => ask("POST", "session/code", { pass, code }));
  };

  return (
    <form className={DOOR} onSubmit={enter} onChange={clear}>
      <Logo size={72} />
      <h1 className="my-2 text-2xl text-normal">{t("Two-step sign-in")}</h1>
      <CodeField value={code} isRecovery={isRecovery} onChange={setCode} />
      <button type="submit" className={push("main", true)} disabled={busy}>
        {t("Sign in")}
      </button>
      <button type="button" className={push("plain", true)} onClick={swap}>
        {isRecovery ? t("Use the app") : t("Use a recovery code")}
      </button>
      <p className={problemText} role="alert">
        {problem}
      </p>
      <button type="button" className="rounded-md px-4 py-2 text-soft hover:bg-hover" onClick={onBack}>
        {t("Back")}
      </button>
    </form>
  );
}
