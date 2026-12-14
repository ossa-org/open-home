import { useState, type FormEvent } from "react";
import { ask } from "../api";
import { Dialog } from "../Dialog";
import { NewPassword } from "../door/NewPassword";
import { useWork } from "../hooks";
import { t } from "../i18n";

type PasswordDialogProps = { name: string; onDone: () => void; onClose: () => void };

/** Changes the password of the person who is signed in. */
export function PasswordDialog({ name, onDone, onClose }: PasswordDialogProps) {
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const { busy, problem, run, clear } = useWork();

  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (await run(() => ask("PUT", "password", { current, password }))) {
      onDone();
    }
  };

  return (
    <Dialog label={t("Change password")} onClose={onClose}>
      <form className="dialog-form" onSubmit={(event) => void save(event)} onChange={clear}>
        <h2>{t("Change password")}</h2>
        <input type="text" className="file" name="username" autoComplete="username" defaultValue={name} tabIndex={-1} aria-hidden="true" />
        <input
          className="field"
          type="password"
          aria-label={t("Current password")}
          placeholder={t("Current password")}
          autoComplete="current-password"
          required
          autoFocus
          value={current}
          onChange={(event) => setCurrent(event.target.value)}
        />
        <NewPassword label={t("New password")} name={name} value={password} onChange={setPassword} />
        <p className="problem" role="alert">
          {problem}
        </p>
        <div className="dialog-actions">
          <button type="button" className="push" onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className="push push-main" disabled={busy}>
            {t("Change")}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
