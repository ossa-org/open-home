import { ask } from "../api";
import { useWork } from "../hooks";
import { t, word } from "../i18n";
import { to } from "../router";
import { tellProblem } from "../Toasts";
import type { Me } from "../types";
import { noticeFor } from "./notices";

const WORDS = {
  password: { text: word("Your password is easy to guess"), action: word("Change") },
  protection: { text: word("Only a password protects your account"), action: word("Set up") },
};

/** Says above a dashboard what is not safe yet, one thing at a time, until it is hidden. */
export function NoticeBar({ me }: { me: Me }) {
  const { busy, run } = useWork(tellProblem);
  const notice = noticeFor(me);
  if (!notice) {
    return null;
  }
  const { text, action } = WORDS[notice];

  return (
    <aside className="notice" aria-label={t("Safety")}>
      <p>
        <Shield />
        {t(text)}
      </p>
      <div>
        <a className="notice-main" {...to("/settings/account")}>
          {t(action)}
        </a>
        <button type="button" disabled={busy} onClick={() => void run(() => ask("DELETE", `notices/${notice}`))}>
          {t("Hide")}
        </button>
      </div>
    </aside>
  );
}

const Shield = () => (
  <svg width="20" height="20" viewBox="0 0 20 20" fill="currentColor" fillRule="evenodd" aria-hidden="true">
    <path d="M10 1 3 3.6v5.2c0 4.6 2.8 8.2 7 10.2 4.2-2 7-5.6 7-10.2V3.6L10 1Zm-.95 5.2a.95.95 0 0 1 1.9 0v4a.95.95 0 0 1-1.9 0v-4ZM10 12.4a1.15 1.15 0 1 0 0 2.3 1.15 1.15 0 0 0 0-2.3Z" />
  </svg>
);
