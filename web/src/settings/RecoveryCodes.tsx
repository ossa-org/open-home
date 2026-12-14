import { Dialog } from "../Dialog";
import { t } from "../i18n";

/** Codes that are shown once. Whoever loses the phone gets in with one of them. */
export function RecoveryCodes({ codes, onClose }: { codes: string[]; onClose: () => void }) {
  const file = `data:text/plain;charset=utf-8,${encodeURIComponent(`Open Home\n\n${codes.join("\n")}\n`)}`;
  return (
    <Dialog label={t("Recovery codes")} onClose={() => undefined}>
      <h2>{t("Recovery codes")}</h2>
      <p>{t("Keep these somewhere safe. Each one works once, and they are not shown again.")}</p>
      <ul className="codes">
        {codes.map((code) => (
          <li key={code}>
            <code>{code}</code>
          </li>
        ))}
      </ul>
      <div className="dialog-actions">
        <a className="push" href={file} download="open-home-recovery-codes.txt">
          {t("Download")}
        </a>
        <button type="button" className="push push-main" onClick={onClose}>
          {t("Done")}
        </button>
      </div>
    </Dialog>
  );
}
