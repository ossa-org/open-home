import { useEffect, useRef, useState, type ReactNode } from "react";
import { t } from "./i18n";
import { ending, problemText, push } from "./styles";

type DialogProps = { label: string; onClose: () => void; children: ReactNode };

const openers = new WeakMap<HTMLDialogElement, Element | null>();

/** Focuses what opened a dialog. When that was in a dialog which is gone, it is what opened that one. */
function goBack(opener: Element | null) {
  let to = opener;
  while (to && !to.isConnected) {
    const gone = to.closest("dialog");
    to = (gone && openers.get(gone)) ?? null;
  }
  if (to instanceof HTMLElement) {
    to.focus();
  }
}

/** A sheet that closes on Escape and on a click outside it. */
export function Dialog({ label, onClose, children }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const [opener] = useState(() => document.activeElement);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog) {
      openers.set(dialog, opener);
      dialog.showModal();
    }
    return () => {
      dialog?.close();
      goBack(opener);
    };
  }, [opener]);

  return (
    <dialog
      ref={ref}
      className="max-h-[min(720px,100dvh-24px)] w-[min(380px,100vw-24px)] rounded-4xl border-[0.5px] border-line bg-paper p-0 text-inherit shadow-[0_18px_50px_rgb(0_0_0/0.3)] backdrop:bg-[rgb(0_0_0/0.3)]"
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
      <div className="grid grid-cols-[minmax(0,1fr)] justify-items-center gap-3 p-6 text-center wrap-anywhere">{children}</div>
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
      <p className={problemText} role="alert">
        {problem}
      </p>
      <div className={ending}>
        <button type="button" className={push()} onClick={onClose}>
          {t("Cancel")}
        </button>
        <button type="button" className={isDanger ? push("danger") : push("main")} disabled={busy} onClick={onConfirm}>
          {action}
        </button>
      </div>
    </Dialog>
  );
}
