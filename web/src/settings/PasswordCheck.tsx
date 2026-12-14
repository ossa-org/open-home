import { useState, type FormEvent } from "react";
import { Dialog } from "../Dialog";
import { useWork } from "../hooks";
import { t } from "../i18n";
import { ending, field, form, problemText, push } from "../styles";

type PasswordCheckProps = {
  title: string;
  text?: string;
  action: string;
  isDanger?: boolean;
  name: string;
  onCheck: (password: string) => Promise<unknown>;
  onClose: () => void;
};

/** Asks for the password before something about the safety of an account changes. */
export function PasswordCheck({ title, text, action, isDanger, name, onCheck, onClose }: PasswordCheckProps) {
  const [password, setPassword] = useState("");
  const { busy, problem, run, clear } = useWork();

  const check = (event: FormEvent) => {
    event.preventDefault();
    void run(() => onCheck(password));
  };

  return (
    <Dialog label={title} onClose={onClose}>
      <form className={form} onSubmit={check} onChange={clear}>
        <h2>{title}</h2>
        {text && <p>{text}</p>}
        <input type="text" className="file" name="username" autoComplete="username" defaultValue={name} tabIndex={-1} aria-hidden="true" />
        <input
          className={field}
          type="password"
          aria-label={t("Current password")}
          placeholder={t("Current password")}
          autoComplete="current-password"
          required
          autoFocus
          value={password}
          onChange={(event) => setPassword(event.target.value)}
        />
        <p className={problemText} role="alert">
          {problem}
        </p>
        <div className={ending}>
          <button type="button" className={push()} onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className={isDanger ? push("danger") : push("main")} disabled={busy}>
            {action}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
