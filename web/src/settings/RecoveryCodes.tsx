import { Dialog } from "../Dialog";
import { t } from "../i18n";
import { ending, push } from "../styles";

/** Codes that are shown once. Whoever loses the phone gets in with one of them. */
export function RecoveryCodes({ codes, onClose }: { codes: string[]; onClose: () => void }) {
  const file = `data:text/plain;charset=utf-8,${encodeURIComponent(`Open Home\n\n${codes.join("\n")}\n`)}`;
  return (
    <Dialog label={t("Recovery codes")} onClose={() => undefined}>
      <h2>{t("Recovery codes")}</h2>
      <p>{t("Keep these somewhere safe. Each one works once, and they are not shown again.")}</p>
      <ul className="grid w-full grid-cols-2 gap-x-3 gap-y-1.5 rounded-2xl bg-tile px-2.5 py-3.5">
        {codes.map((code) => (
          <li key={code}>
            <code className="font-mono text-xs/normal whitespace-nowrap select-all">{code}</code>
          </li>
        ))}
      </ul>
      <div className={ending}>
        <a className={push()} href={file} download="open-home-recovery-codes.txt">
          {t("Download")}
        </a>
        <button type="button" className={push("main")} onClick={onClose}>
          {t("Done")}
        </button>
      </div>
    </Dialog>
  );
}
