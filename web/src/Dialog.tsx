import { useEffect, useRef, type ReactNode } from "react";
import { t } from "./i18n";

type DialogProps = { label: string; onClose: () => void; children: ReactNode };

/** A sheet that closes on Escape and on a click outside it. */
export function Dialog({ label, onClose, children }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);

  return (
    <dialog
      ref={ref}
      className="dialog"
      aria-label={label}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div className="dialog-body">{children}</div>
    </dialog>
  );
}

type ConfirmProps = {
  title: string;
  text: string;
  action: string;
  isDanger?: boolean;
  busy?: boolean;
  problem?: string;
  onConfirm: () => void;
  onClose: () => void;
};

/** Asks before something that cannot be taken back. */
export function Confirm({ title, text, action, isDanger, busy, problem, onConfirm, onClose }: ConfirmProps) {
  return (
    <Dialog label={title} onClose={onClose}>
      <h2>{title}</h2>
      <p>{text}</p>
      <p className="problem" role="alert">
        {problem}
      </p>
      <div className="dialog-actions">
        <button type="button" className="push" onClick={onClose}>
          {t("Cancel")}
        </button>
        <button type="button" className={isDanger ? "push push-danger" : "push push-main"} disabled={busy} onClick={onConfirm}>
          {action}
        </button>
      </div>
    </Dialog>
  );
}
