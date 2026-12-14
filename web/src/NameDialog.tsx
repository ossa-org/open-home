import { useState } from "react";
import { Dialog } from "./Dialog";
import { t } from "./i18n";
import { ending, field, form, problemText, push } from "./styles";

type NameDialogProps = {
  title: string;
  action: string;
  name?: string;
  problem?: string;
  remove?: { label: string; onRemove: () => void };
  onDone: (name: string) => Promise<void>;
  onClose: () => void;
};

/** Asks for a name, and can offer to take the named thing away. */
export function NameDialog({ title, action, name = "", problem, remove, onDone, onClose }: NameDialogProps) {
  const [text, setText] = useState(name);
  const [busy, setBusy] = useState(false);

  return (
    <Dialog label={title} onClose={onClose}>
      <form
        className={form}
        onSubmit={(event) => {
          event.preventDefault();
          setBusy(true);
          void onDone(text.trim()).finally(() => setBusy(false));
        }}
      >
        <h2>{title}</h2>
        <input
          className={field}
          aria-label={t("Name")}
          placeholder={t("Name")}
          maxLength={40}
          required
          pattern=".*\S.*"
          value={text}
          autoFocus
          onChange={(event) => setText(event.target.value)}
        />
        <p className={problemText} role="alert">
          {problem}
        </p>
        <div className={ending}>
          <button type="button" className={push()} onClick={onClose}>
            {t("Cancel")}
          </button>
          <button type="submit" className={push("main")} disabled={busy}>
            {action}
          </button>
        </div>
        {remove && (
          <button type="button" className={push("remove", true)} onClick={remove.onRemove}>
            {remove.label}
          </button>
        )}
      </form>
    </Dialog>
  );
}
